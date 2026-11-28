//! Opening, creating and closing notebooks; automatic backups; external opens.

use crate::actor::{lock, NotebookActor, NotebookCtx, NotebookInfo, SystemClock};
use crate::error::ApiError;
use crate::state::AppState;
use notebook_app::{Clock, TracedMachine};
use notebook_domain::machines::backup::{Backup, BackupEffect, BackupEvent, BackupState};
use notebook_domain::machines::external_open::{ExternalOpen, OpenRequestEffect, OpenRequestEvent, OpenRequestState};
use notebook_domain::machines::session::OpenMode;
use notebook_domain::{Name, Timestamp};
use notebook_platform::backup::{backup_dir, backup_file_name, latest_backup_ms, rotate};
use notebook_platform::filename::unique_note_path;
#[cfg(test)]
use notebook_storage_sqlite::open_notebook;
use notebook_storage_sqlite::{create_notebook, open_notebook_in, peek_notebook_id, OpenedNotebook, NOTE_EXTENSION};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tracing::{error, info, warn};

pub const DEFAULT_NOTEBOOK_NAME: &str = "My Notebook";
pub const NOTEBOOKS_EVENT: &str = "notebooks-changed";
/// Back up shortly after opening, when the user is unlikely to be mid-burst.
const BACKUP_DELAY: Duration = Duration::from_secs(45);

fn file_label(path: &Path) -> String {
    path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

/// Open `path` (or return it if already open).
pub fn open_path(app: &AppHandle, path: &Path) -> Result<NotebookInfo, ApiError> {
    let state = app.state::<AppState>();
    if let Some(a) = state.find_by_path(path) {
        return Ok(a.info());
    }
    // Refuse copies of an open notebook *before* touching the file (no lock, no migration).
    if let Some(existing) = peek_notebook_id(path).and_then(|id| state.find_by_id(&id)) {
        return Err(duplicate(path, &existing.info().name));
    }
    let opened =
        open_notebook_in(path, Some(&state.paths.backups)).map_err(|e| ApiError::from(e).about(&file_label(path)))?;
    if opened.mode == OpenMode::ReadOnlyVersionTooNew {
        state.push_notice(ApiError::new(
            "read_only",
            format!("{} was made by a newer version of Notebook and is open read-only.", file_label(path)),
        ));
    }
    activate(app, opened)
}

fn duplicate(path: &Path, open_name: &str) -> ApiError {
    ApiError::new(
        "open_duplicate",
        format!("{} is a copy of the open notebook \"{open_name}\". Close that one first.", file_label(path)),
    )
}

/// Register an opened notebook with the app.
pub fn activate(app: &AppHandle, opened: OpenedNotebook) -> Result<NotebookInfo, ApiError> {
    let state = app.state::<AppState>();
    let actor = NotebookActor::spawn(opened)?;
    let info = actor.info();
    if let Some(existing) = state.find_by_id(&info.id) {
        // Two different files with the same notebook id (a copied file): refuse, ids must be unique.
        drop(actor);
        warn!(path = %info.path.display(), "notebook id already open from another file");
        return Err(duplicate(&info.path, &existing.info().name));
    }
    let actor = state.add_notebook(actor);
    lock(&state.settings).remember_open(&info.path);
    state.save_settings();
    schedule_backup(app, Arc::downgrade(&actor));
    Ok(info)
}

/// File → New notebook: `Documents\Notebook\<Name>.note`, seeded like OneNote.
pub fn create(app: &AppHandle, raw_name: &str) -> Result<NotebookInfo, ApiError> {
    let state = app.state::<AppState>();
    let name = Name::parse(raw_name).map_err(|e| ApiError::new("invalid", e.to_string()))?;
    // The folder may have been deleted while the app was running.
    std::fs::create_dir_all(&state.paths.notebooks)
        .map_err(|_| ApiError::new("io", "The Notebook folder in Documents could not be created."))?;
    let path = unique_note_path(&state.paths.notebooks, name.as_str(), NOTE_EXTENSION);
    let store = create_notebook(&path, &name)?;
    activate(app, seed(store)?)
}

/// Default notebook on first run: open it if it exists, otherwise create it.
pub fn open_or_create_default(app: &AppHandle) -> Result<NotebookInfo, ApiError> {
    let dir = app.state::<AppState>().paths.notebooks.clone();
    let path = dir.join(format!("{DEFAULT_NOTEBOOK_NAME}.{NOTE_EXTENSION}"));
    if path.exists() {
        return open_path(app, &path);
    }
    create(app, DEFAULT_NOTEBOOK_NAME)
}

/// A new notebook starts like OneNote's: one section with one page.
fn seed(store: notebook_storage_sqlite::SqliteNotebook) -> Result<OpenedNotebook, ApiError> {
    let ctx = NotebookCtx::new(store);
    let s = ctx.sections.create("Quick Notes", None)?;
    ctx.pages.create_page(s.id, "")?;
    let NotebookCtx { store, sections, pages, tags, images } = ctx;
    drop((sections, pages, tags, images));
    let store = std::rc::Rc::try_unwrap(store).map_err(|_| ApiError::internal("seed"))?;
    Ok(OpenedNotebook { store, mode: OpenMode::ReadWrite })
}

pub fn close(app: &AppHandle, id: &str) -> Result<(), ApiError> {
    let state = app.state::<AppState>();
    let path = state.close_notebook(id).ok_or_else(ApiError::no_notebook)?;
    lock(&state.settings).forget_open(&path);
    state.save_settings();
    info!(path = %path.display(), "notebook closed by user");
    Ok(())
}

// ── Backups (machine #13) ──────────────────────────────────

fn schedule_backup(app: &AppHandle, actor: Weak<NotebookActor>) {
    let root = app.state::<AppState>().paths.backups.clone();
    std::thread::spawn(move || {
        std::thread::sleep(BACKUP_DELAY);
        let Some(actor) = actor.upgrade() else { return }; // closed meanwhile
        if actor.info().read_only {
            return;
        }
        let result = tauri::async_runtime::block_on(actor.call(move |ctx| run_backup(ctx, &root)));
        if let Err(e) = result {
            warn!(code = e.code, "backup job could not run");
        }
    });
}

/// Executes the backup machine's effects on the storage thread.
pub fn run_backup(ctx: &NotebookCtx, root: &Path) -> BackupState {
    let (name, id) = match (ctx.store.notebook_name(), ctx.store.notebook_id()) {
        (Ok(n), Ok(i)) => (n, i.to_string()),
        _ => return BackupState::Failed,
    };
    let dir = backup_dir(root, &name, &id);
    let now = SystemClock.now();
    let mut m = TracedMachine::<Backup>::new(BackupState::Idle, id.clone());
    let mut queue: VecDeque<BackupEffect> =
        m.fire(BackupEvent::Check { now, last: latest_backup_ms(&dir).map(Timestamp) }).unwrap_or_default().into();
    while let Some(fx) = queue.pop_front() {
        let next = match fx {
            BackupEffect::Copy => {
                let dest = dir.join(backup_file_name(&name, now.0));
                let r = std::fs::create_dir_all(&dir)
                    .map_err(|e| e.to_string())
                    .and_then(|()| ctx.store.backup_to(&dest).map_err(|e| e.to_string()));
                match r {
                    Ok(()) => {
                        info!(dest = %dest.display(), "backup written");
                        BackupEvent::Copied
                    }
                    Err(e) => {
                        error!(error = %e, "backup failed");
                        BackupEvent::Failed
                    }
                }
            }
            BackupEffect::Rotate { keep } => match rotate(&dir, keep) {
                Ok(n) => {
                    info!(removed = n, "old backups rotated");
                    BackupEvent::Rotated
                }
                Err(e) => {
                    error!(error = %e, "backup rotation failed");
                    BackupEvent::Failed
                }
            },
            BackupEffect::LogFailure => continue,
        };
        queue.extend(m.fire(next).unwrap_or_default());
    }
    *m.state()
}

// ── External open (machine #14) ────────────────────────────

/// A `.note` path arrived from Explorer, a second instance or the command line.
pub fn handle_external(app: &AppHandle, path: PathBuf) {
    let state = app.state::<AppState>();
    let mut m = TracedMachine::<ExternalOpen>::new(OpenRequestState::Received, path.display().to_string());
    let is_note = path.extension().is_some_and(|e| e.eq_ignore_ascii_case(NOTE_EXTENSION)) && path.is_file();
    let already = state.find_by_path(&path);
    let mut target = already.as_ref().map(|a| a.id());
    let mut last_error: Option<ApiError> = None;
    let mut queue: VecDeque<OpenRequestEffect> = m
        .fire(OpenRequestEvent::Validated { is_note_file: is_note, already_open: already.is_some() })
        .unwrap_or_default()
        .into();
    while let Some(fx) = queue.pop_front() {
        let next = match fx {
            OpenRequestEffect::Open => match open_path(app, &path) {
                Ok(info) => {
                    target = Some(info.id);
                    Some(OpenRequestEvent::Opened)
                }
                Err(e) => {
                    last_error = Some(e);
                    Some(OpenRequestEvent::Failed)
                }
            },
            OpenRequestEffect::FocusWindow => {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.show();
                    let _ = w.set_focus();
                }
                None
            }
            OpenRequestEffect::SelectNotebook => {
                *lock(&state.focus_request) = target.clone();
                None
            }
            OpenRequestEffect::ShowNotANoteFile => {
                state.push_notice(ApiError::new(
                    "open_not_note",
                    format!("{} is not a Notebook (.note) file.", file_label(&path)),
                ));
                None
            }
            OpenRequestEffect::ShowOpenError => {
                if let Some(e) = last_error.take() {
                    state.push_notice(e);
                }
                None
            }
        };
        if let Some(ev) = next {
            queue.extend(m.fire(ev).unwrap_or_default());
        }
    }
    let _ = app.emit(NOTEBOOKS_EVENT, ());
}

/// `.note` paths among process arguments (file association / second instance).
pub fn note_args(args: &[String]) -> Vec<PathBuf> {
    args.iter()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from)
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(NOTE_EXTENSION)))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn ext_note_args_ignore_flags_and_other_files() {
        let args: Vec<String> =
            ["notebook.exe", "--flag", "C:\\a\\Work.note", "x.txt", "D:\\b.NOTE"].iter().map(|s| (*s).into()).collect();
        assert_eq!(note_args(&args), vec![PathBuf::from("C:\\a\\Work.note"), PathBuf::from("D:\\b.NOTE")]);
    }

    #[test]
    fn backup_runs_once_per_day_and_rotates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("B.note");
        let store = create_notebook(&path, &Name::parse("B").unwrap()).unwrap();
        let ctx = NotebookCtx::new(store);
        let root = dir.path().join("Backups");
        assert_eq!(run_backup(&ctx, &root), BackupState::Idle);
        let sub = std::fs::read_dir(&root).unwrap().next().unwrap().unwrap().path();
        assert_eq!(std::fs::read_dir(&sub).unwrap().count(), 1);
        // Second run the same day: nothing new.
        run_backup(&ctx, &root);
        assert_eq!(std::fs::read_dir(&sub).unwrap().count(), 1);
        // The backup is itself a valid notebook.
        let b = std::fs::read_dir(&sub).unwrap().next().unwrap().unwrap().path();
        assert!(open_notebook(&b).is_ok());
    }
}
