//! Schema and migrations for the `.note` format.

use notebook_domain::machines::session::CURRENT_SCHEMA_VERSION;
use rusqlite::Connection;

/// "NOTE" in ASCII. Files with any other application id are rejected.
pub const APPLICATION_ID: i32 = 0x4E4F_5445;
pub const NOTE_EXTENSION: &str = "note";
/// Blob chunk size: allows images of any size, well under SQLite's per-value limit.
pub const CHUNK_SIZE: usize = 4 * 1024 * 1024;
/// Per-value limit enforced on every connection (DoS guard for hostile files).
pub const MAX_VALUE_BYTES: i32 = 64 * 1024 * 1024;

/// One schema step `from → from + 1`, applied inside the caller's transaction.
pub struct Migration {
    pub from: u32,
    pub sql: &'static str,
}

/// Ordered schema steps. Add new steps at the end; never edit shipped ones.
pub const MIGRATIONS: &[Migration] = &[Migration { from: 0, sql: SCHEMA_V1 }, Migration { from: 1, sql: V1_TO_V2 }];

/// v1 → v2: tag items carry their text (for the Tags pane); lookup indexes.
const V1_TO_V2: &str = r"
CREATE TABLE tag_item (
    container_id TEXT NOT NULL REFERENCES container(id) ON DELETE CASCADE,
    idx          INTEGER NOT NULL,
    tag          TEXT NOT NULL,
    text         TEXT NOT NULL,
    done         INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (container_id, idx)
) STRICT;
CREATE INDEX tag_item_by_tag ON tag_item(tag);
DROP TABLE tag_use;
CREATE INDEX section_by_group ON section(group_id, sort_key);
CREATE INDEX group_by_parent ON section_group(parent_id, sort_key);
CREATE INDEX blob_ref_by_hash ON blob_ref(hash);
";

const SCHEMA_V1: &str = r"
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

CREATE TABLE section_group (
    id         TEXT PRIMARY KEY,
    parent_id  TEXT REFERENCES section_group(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    sort_key   TEXT NOT NULL,
    deleted_at INTEGER
) STRICT;

CREATE TABLE section (
    id         TEXT PRIMARY KEY,
    group_id   TEXT REFERENCES section_group(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    color      TEXT NOT NULL,
    sort_key   TEXT NOT NULL,
    deleted_at INTEGER
) STRICT;

CREATE TABLE page (
    id             TEXT PRIMARY KEY,
    section_id     TEXT NOT NULL REFERENCES section(id) ON DELETE CASCADE,
    parent_page_id TEXT REFERENCES page(id) ON DELETE CASCADE,
    level          INTEGER NOT NULL CHECK (level BETWEEN 0 AND 2),
    title          TEXT NOT NULL,
    sort_key       TEXT NOT NULL,
    created_at     INTEGER NOT NULL,
    modified_at    INTEGER NOT NULL,
    deleted_at     INTEGER,
    rev            INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX page_by_section ON page(section_id, sort_key);
CREATE INDEX page_by_parent ON page(parent_page_id);

CREATE TABLE container (
    id           TEXT PRIMARY KEY,
    page_id      TEXT NOT NULL REFERENCES page(id) ON DELETE CASCADE,
    kind         TEXT NOT NULL CHECK (kind IN ('text', 'image')),
    x            REAL NOT NULL,
    y            REAL NOT NULL,
    width        REAL NOT NULL,
    z            INTEGER NOT NULL,
    content_json TEXT NOT NULL,
    plain_text   TEXT NOT NULL,
    rev          INTEGER NOT NULL
) STRICT;
CREATE INDEX container_by_page ON container(page_id);

CREATE TABLE blob (
    hash       TEXT PRIMARY KEY,
    mime       TEXT NOT NULL,
    byte_len   INTEGER NOT NULL,
    width      INTEGER,
    height     INTEGER,
    created_at INTEGER NOT NULL
) STRICT;

CREATE TABLE blob_chunk (
    hash TEXT NOT NULL REFERENCES blob(hash) ON DELETE CASCADE,
    idx  INTEGER NOT NULL,
    data BLOB NOT NULL,
    PRIMARY KEY (hash, idx)
) STRICT;

CREATE TABLE rendition (
    hash    TEXT NOT NULL REFERENCES blob(hash) ON DELETE CASCADE,
    max_dim INTEGER NOT NULL,
    mime    TEXT NOT NULL,
    data    BLOB NOT NULL,
    PRIMARY KEY (hash, max_dim)
) STRICT;

CREATE TABLE blob_ref (
    container_id TEXT NOT NULL REFERENCES container(id) ON DELETE CASCADE,
    hash         TEXT NOT NULL REFERENCES blob(hash),
    PRIMARY KEY (container_id, hash)
) STRICT;

CREATE TABLE tag_def (
    id    TEXT PRIMARY KEY,
    name  TEXT NOT NULL,
    icon  TEXT NOT NULL,
    color TEXT NOT NULL
) STRICT;

CREATE TABLE tag_use (
    container_id TEXT NOT NULL REFERENCES container(id) ON DELETE CASCADE,
    node_path    TEXT NOT NULL,
    tag_id       TEXT NOT NULL REFERENCES tag_def(id) ON DELETE CASCADE,
    done         INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (container_id, node_path, tag_id)
) STRICT;

CREATE VIRTUAL TABLE page_fts USING fts5(
    title, body, page_id UNINDEXED,
    tokenize = 'unicode61 remove_diacritics 2'
);
";

/// Connection settings applied to every `.note` connection, before anything else.
pub fn apply_pragmas(conn: &Connection, read_only: bool) -> rusqlite::Result<()> {
    use rusqlite::limits::Limit;
    // Security: hostile schemas cannot invoke side-effecting functions from views/triggers.
    conn.pragma_update(None, "trusted_schema", "OFF")?;
    conn.pragma_update(None, "cell_size_check", "ON")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, MAX_VALUE_BYTES)?;
    conn.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    if read_only {
        conn.pragma_update(None, "query_only", "ON")?;
    } else {
        // Single file at rest (no -wal/-shm), fully durable commits,
        // and an exclusive lock so a second process can't corrupt the file.
        conn.pragma_update(None, "journal_mode", "DELETE")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
    }
    Ok(())
}

/// Apply `migrations` to bring `conn` from `from` up to `to`, atomically.
pub fn migrate(conn: &mut Connection, from: u32, to: u32, migrations: &[Migration]) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    for v in from..to {
        let step = migrations.iter().find(|m| m.from == v).ok_or_else(|| {
            rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(1), Some(format!("no migration from schema v{v}")))
        })?;
        tx.execute_batch(step.sql)?;
        tracing::info!(from = v, to = v + 1, "applied schema migration");
    }
    tx.pragma_update(None, "user_version", to)?;
    tx.commit()
}

pub const fn current_version() -> u32 {
    CURRENT_SCHEMA_VERSION
}
