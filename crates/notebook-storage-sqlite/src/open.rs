//! Creating and opening `.note` files, driven by the notebook-session state machine.
//!
//! The machine decides *what* happens next; this module only executes its
//! effects. Every failure ends in a well-defined `FailureReason`, so the UI can
//! show a specific recovery dialog (retry / read-only / restore backup).

use crate::schema::{apply_pragmas, current_version, migrate, Migration, APPLICATION_ID, MIGRATIONS};
use crate::store::SqliteNotebook;
use notebook_app::TracedMachine;
use notebook_domain::machines::session::{
    FailureReason, NotebookSession, OpenMode, SessionEffect, SessionEvent, SessionState,
};
use notebook_domain::{Name, NotebookId};
use rusqlite::{Connection, ErrorCode, OpenFlags};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use thiserror::Error;
use tracing::{error, info, instrument, warn};

#[derive(Debug, Error)]
#[error("cannot open notebook ({reason:?}): {detail}")]
pub struct OpenError {
    pub reason: FailureReason,
    pub detail: String,
}

impl OpenError {
    fn new(reason: FailureReason, detail: impl Into<String>) -> Self {
        Self { reason, detail: detail.into() }
    }
}

pub struct OpenedNotebook {
    pub store: SqliteNotebook,
    pub mode: OpenMode,
}

impl std::fmt::Debug for OpenedNotebook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenedNotebook").field("store", &self.store).field("mode", &self.mode).finish()
    }
}

fn classify(e: &rusqlite::Error) -> FailureReason {
    match e {
        rusqlite::Error::SqliteFailure(f, _) => match f.code {
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => FailureReason::Locked,
            ErrorCode::CannotOpen | ErrorCode::NotFound => FailureReason::NotFound,
            ErrorCode::PermissionDenied | ErrorCode::ReadOnly => FailureReason::AccessDenied,
            ErrorCode::NotADatabase => FailureReason::NotANoteFile,
            _ => FailureReason::Corrupt,
        },
        _ => FailureReason::Corrupt,
    }
}

fn sql_err(e: &rusqlite::Error) -> OpenError {
    OpenError::new(classify(e), e.to_string())
}

/// Create a brand-new `.note` file. Refuses to overwrite an existing file.
#[instrument]
pub fn create_notebook(path: &Path, name: &Name) -> Result<SqliteNotebook, OpenError> {
    // `create_new` is atomic: no TOCTOU window between "exists?" and "create".
    std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| {
        let reason = match e.kind() {
            std::io::ErrorKind::PermissionDenied => FailureReason::AccessDenied,
            std::io::ErrorKind::AlreadyExists => FailureReason::Locked,
            _ => FailureReason::NotFound,
        };
        OpenError::new(reason, e.to_string())
    })?;
    let mut conn =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)
            .map_err(|e| sql_err(&e))?;
    apply_pragmas(&conn, false).map_err(|e| sql_err(&e))?;
    conn.pragma_update(None, "application_id", APPLICATION_ID).map_err(|e| sql_err(&e))?;
    migrate(&mut conn, 0, current_version(), MIGRATIONS).map_err(|e| sql_err(&e))?;
    conn.execute(
        "INSERT INTO meta (key, value) VALUES ('name', ?1), ('notebook_id', ?2), ('format_version', ?3), ('app_version_created', ?4)",
        rusqlite::params![name.as_str(), NotebookId::new().to_string(), current_version().to_string(), env!("CARGO_PKG_VERSION")],
    )
    .map_err(|e| sql_err(&e))?;
    info!(path = %path.display(), "notebook created");
    Ok(SqliteNotebook { conn, path: path.to_path_buf(), read_only: false })
}

/// Open an existing `.note` file (treated as untrusted input).
/// Pre-migration backups are written next to the file.
pub fn open_notebook(path: &Path) -> Result<OpenedNotebook, OpenError> {
    open_notebook_in(path, None)
}

/// Like [`open_notebook`], writing pre-migration backups into `backup_dir`.
pub fn open_notebook_in(path: &Path, backup_dir: Option<&Path>) -> Result<OpenedNotebook, OpenError> {
    open_inner(path, MIGRATIONS, current_version(), backup_dir)
}

/// Read a file's notebook id without opening it for writing (no lock, no migration).
/// `None` if it is not a readable `.note` file.
pub fn peek_notebook_id(path: &Path) -> Option<String> {
    let conn =
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    conn.pragma_update(None, "query_only", "ON").ok()?;
    let app_id: i32 = conn.pragma_query_value(None, "application_id", |r| r.get(0)).ok()?;
    if app_id != APPLICATION_ID {
        return None;
    }
    conn.query_row("SELECT value FROM meta WHERE key = 'notebook_id'", [], |r| r.get(0)).ok()
}

/// Same as [`open_notebook`] with an explicit migration set (used by tests).
#[instrument(skip(migrations))]
pub fn open_with_migrations(
    path: &Path,
    migrations: &[Migration],
    supported: u32,
) -> Result<OpenedNotebook, OpenError> {
    open_inner(path, migrations, supported, None)
}

fn open_inner(
    path: &Path,
    migrations: &[Migration],
    supported: u32,
    backup_dir: Option<&Path>,
) -> Result<OpenedNotebook, OpenError> {
    let mut machine = TracedMachine::<NotebookSession>::new(SessionState::Closed, path.display().to_string());
    let mut ctx = Ctx {
        path: path.to_path_buf(),
        conn: None,
        read_only: false,
        failure: None,
        backup_dir: backup_dir.map(Path::to_path_buf),
    };
    let mut pending: VecDeque<SessionEffect> = fire(&mut machine, SessionEvent::OpenRequested).into();

    // Effect interpreter loop: execute effects in order, feed resulting events back in.
    while let Some(effect) = pending.pop_front() {
        let next_event = match effect {
            SessionEffect::OpenFile => Some(ctx.open_file(supported)),
            SessionEffect::RunIntegrityCheck => Some(ctx.integrity_check()),
            SessionEffect::BackupBeforeMigration { from } => ctx.backup_before_migration(from),
            SessionEffect::RunMigrations { from, to } => Some(ctx.run_migrations(from, to, migrations)),
            SessionEffect::RestorePreMigrationBackup => {
                // Migrations run in a single transaction, so the file was rolled back;
                // the pre-migration copy is kept on disk for manual recovery.
                None
            }
            SessionEffect::NotifyOpened(mode) => {
                let conn = ctx.conn.take().ok_or_else(|| OpenError::new(FailureReason::Corrupt, "no connection"))?;
                info!(?mode, "notebook opened");
                return Ok(OpenedNotebook {
                    store: SqliteNotebook { conn, path: ctx.path, read_only: mode != OpenMode::ReadWrite },
                    mode,
                });
            }
            SessionEffect::ShowFailure(reason) => {
                let detail = ctx.failure.take().unwrap_or_default();
                error!(?reason, %detail, "notebook open failed");
                return Err(OpenError::new(reason, detail));
            }
            SessionEffect::FlushPendingSaves | SessionEffect::CloseFile | SessionEffect::NotifyClosed => None,
        };
        if let Some(ev) = next_event {
            pending.extend(fire(&mut machine, ev));
        }
    }
    Err(OpenError::new(FailureReason::Corrupt, format!("open ended in unexpected state {:?}", machine.state())))
}

fn fire(m: &mut TracedMachine<NotebookSession>, e: SessionEvent) -> Vec<SessionEffect> {
    m.fire(e).unwrap_or_default()
}

struct Ctx {
    path: PathBuf,
    conn: Option<Connection>,
    read_only: bool,
    failure: Option<String>,
    backup_dir: Option<PathBuf>,
}

impl Ctx {
    fn fail(&mut self, reason: FailureReason, detail: impl Into<String>) -> SessionEvent {
        self.failure = Some(detail.into());
        SessionEvent::OpenFailed(reason)
    }

    fn open_file(&mut self, supported: u32) -> SessionEvent {
        if !self.path.is_file() {
            return self.fail(FailureReason::NotFound, format!("{} does not exist", self.path.display()));
        }
        let conn = match Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) {
            Ok(c) => c,
            Err(e) => return self.fail(classify(&e), e.to_string()),
        };
        // Identity check first, before touching anything else.
        let app_id: i32 = match conn.pragma_query_value(None, "application_id", |r| r.get(0)) {
            Ok(v) => v,
            Err(e) => return self.fail(classify(&e), e.to_string()),
        };
        if app_id != APPLICATION_ID {
            return self.fail(FailureReason::NotANoteFile, format!("application_id {app_id:#x}"));
        }
        let version: u32 = match conn.pragma_query_value(None, "user_version", |r| r.get(0)) {
            Ok(v) => v,
            Err(e) => return self.fail(classify(&e), e.to_string()),
        };
        if version == 0 {
            return self.fail(FailureReason::Corrupt, "schema version 0");
        }
        let conn = if version > supported {
            // Never write to a file from the future: reopen strictly read-only.
            drop(conn);
            match Connection::open_with_flags(
                &self.path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            ) {
                Ok(c) => {
                    self.read_only = true;
                    c
                }
                Err(e) => return self.fail(classify(&e), e.to_string()),
            }
        } else {
            conn
        };
        if let Err(e) = apply_pragmas(&conn, self.read_only) {
            return self.fail(classify(&e), e.to_string());
        }
        if !self.read_only {
            // Acquire and keep the exclusive lock now so a second instance fails fast as `Locked`.
            if let Err(e) = conn.execute_batch("BEGIN EXCLUSIVE; COMMIT;") {
                return self.fail(classify(&e), e.to_string());
            }
        }
        self.conn = Some(conn);
        SessionEvent::HeaderRead { version, supported }
    }

    fn integrity_check(&mut self) -> SessionEvent {
        let Some(conn) = self.conn.as_ref() else { return SessionEvent::IntegrityFailed };
        let result: rusqlite::Result<String> = conn.query_row("PRAGMA quick_check(1)", [], |r| r.get(0));
        match result {
            Ok(s) if s == "ok" => {}
            Ok(s) => {
                warn!(detail = %s, "integrity check failed");
                self.failure = Some(s);
                return SessionEvent::IntegrityFailed;
            }
            Err(e) => {
                self.failure = Some(e.to_string());
                return SessionEvent::IntegrityFailed;
            }
        }
        // We never create triggers or views. Any present were planted: refuse the file.
        let planted: rusqlite::Result<i64> =
            conn.query_row("SELECT count(*) FROM sqlite_schema WHERE type IN ('trigger', 'view')", [], |r| r.get(0));
        match planted {
            Ok(0) => SessionEvent::IntegrityOk,
            Ok(n) => {
                warn!(count = n, "file contains unexpected triggers/views");
                self.failure = Some(format!("{n} unexpected schema objects"));
                SessionEvent::IntegrityFailed
            }
            Err(e) => {
                self.failure = Some(e.to_string());
                SessionEvent::IntegrityFailed
            }
        }
    }

    /// On failure, records it; the queued `RunMigrations` effect then reports `MigrationFailed`.
    fn backup_before_migration(&mut self, from: u32) -> Option<SessionEvent> {
        let Some(conn) = self.conn.as_ref() else {
            self.failure = Some("no connection".into());
            return None;
        };
        let stem = self.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "notebook".into());
        let dest = match &self.backup_dir {
            Some(dir) => {
                let _ = std::fs::create_dir_all(dir);
                dir.join(format!("{stem}.pre-v{from}.note"))
            }
            None => self.path.with_extension(format!("pre-v{from}.note")),
        };
        let result = (|| -> rusqlite::Result<()> {
            let mut out = Connection::open(&dest)?;
            let b = rusqlite::backup::Backup::new(conn, &mut out)?;
            b.run_to_completion(256, std::time::Duration::ZERO, None)
        })();
        match result {
            Ok(()) => {
                info!(backup = %dest.display(), "pre-migration backup written");
                None
            }
            Err(e) => {
                // No backup → no migration. Safety over convenience.
                self.failure = Some(format!("pre-migration backup failed: {e}"));
                None
            }
        }
    }

    fn run_migrations(&mut self, from: u32, to: u32, migrations: &[Migration]) -> SessionEvent {
        if self.failure.is_some() {
            // No backup → no migration. Safety over convenience.
            return SessionEvent::MigrationFailed;
        }
        let Some(conn) = self.conn.as_mut() else { return SessionEvent::MigrationFailed };
        match migrate(conn, from, to, migrations) {
            Ok(()) => SessionEvent::MigrationSucceeded,
            Err(e) => {
                self.failure = Some(e.to_string());
                SessionEvent::MigrationFailed
            }
        }
    }
}
