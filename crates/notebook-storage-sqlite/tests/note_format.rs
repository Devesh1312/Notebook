#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
//! FMT-* / SEC-* tests for the `.note` file format, plus the shared CON-* contract.

use notebook_app::services::index_of;
use notebook_app::{BlobStore, PageReader, PageWriter, SearchIndex, SectionStore};
use notebook_domain::machines::session::{FailureReason, OpenMode, CURRENT_SCHEMA_VERSION};
use notebook_domain::{Container, ContainerKind, Name, Page, Section, SectionId, SortKey, Timestamp};
use notebook_storage_sqlite::{
    create_notebook, open_notebook, open_with_migrations, Migration, SqliteNotebook, APPLICATION_ID, CHUNK_SIZE,
};
use notebook_testkit::doc;
use rusqlite::Connection;
use std::path::PathBuf;
use tempfile::TempDir;

/// Keeps the temp dir alive as long as the store.
struct TempNotebook {
    store: SqliteNotebook,
    _dir: TempDir,
}

impl std::ops::Deref for TempNotebook {
    type Target = SqliteNotebook;
    fn deref(&self) -> &SqliteNotebook {
        &self.store
    }
}

fn new_notebook() -> TempNotebook {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("Test.note");
    let store = create_notebook(&path, &Name::parse("Test").unwrap()).unwrap();
    TempNotebook { store, _dir: dir }
}

/// CON-*: the SQLite adapter passes the exact same contract as the in-memory fake.
mod contract {
    use super::*;
    notebook_testkit::store_contract_tests!(new_notebook());
}

fn temp_path(name: &str) -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let p = dir.path().join(name);
    (dir, p)
}

fn seed(store: &SqliteNotebook) -> (Section, Page, Container) {
    let s = Section {
        id: SectionId::new(),
        name: Name::parse("Work").unwrap(),
        group_id: None,
        color: "#2E8B57".into(),
        sort_key: SortKey::first(),
        deleted_at: None,
    };
    store.insert_section(&s).unwrap();
    let p = Page::new_top_level(s.id, "Plan".into(), SortKey::first(), Timestamp(10));
    store.insert_page(&p).unwrap();
    let mut c = Container::new(p.id, ContainerKind::Text, 5.0, 6.0, 300.0, doc("persist me"));
    c.rev = store.upsert_container(&c, &index_of(&c.content_json), None, Timestamp(11)).unwrap();
    (s, p, c)
}

#[test]
fn fmt_create_close_reopen_roundtrip() {
    let (_d, path) = temp_path("Round.note");
    let store = create_notebook(&path, &Name::parse("Round").unwrap()).unwrap();
    let (s, p, c) = seed(&store);
    store.close().unwrap();

    let opened = open_notebook(&path).unwrap();
    assert_eq!(opened.mode, OpenMode::ReadWrite);
    let st = &opened.store;
    assert_eq!(st.notebook_name().unwrap(), "Round");
    assert_eq!(st.list_sections().unwrap(), vec![s]);
    let mut got_p = st.get_page(p.id).unwrap();
    got_p.modified_at = p.modified_at; // touched by container save
    assert_eq!(got_p, p);
    assert_eq!(st.list_containers(p.id).unwrap(), vec![c]);
    assert_eq!(st.search("persist", 5).unwrap().len(), 1);
}

#[test]
fn fmt_single_file_at_rest_no_sidecars() {
    let (dir, path) = temp_path("Single.note");
    let store = create_notebook(&path, &Name::parse("S").unwrap()).unwrap();
    seed(&store);
    store.close().unwrap();
    let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(files, vec![std::ffi::OsString::from("Single.note")]);
}

#[test]
fn fmt_file_identity_pragmas() {
    let (_d, path) = temp_path("Id.note");
    create_notebook(&path, &Name::parse("Id").unwrap()).unwrap().close().unwrap();
    let raw = Connection::open(&path).unwrap();
    let app_id: i32 = raw.pragma_query_value(None, "application_id", |r| r.get(0)).unwrap();
    let ver: u32 = raw.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(app_id, APPLICATION_ID);
    assert_eq!(ver, CURRENT_SCHEMA_VERSION);
}

#[test]
fn fmt_create_refuses_to_overwrite() {
    let (_d, path) = temp_path("Exists.note");
    std::fs::write(&path, b"important").unwrap();
    assert!(create_notebook(&path, &Name::parse("X").unwrap()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"important");
}

#[test]
fn fmt_missing_file_is_not_found() {
    let (_d, path) = temp_path("Nope.note");
    assert_eq!(open_notebook(&path).unwrap_err().reason, FailureReason::NotFound);
}

#[test]
fn fmt_foreign_sqlite_db_is_not_a_note_file() {
    let (_d, path) = temp_path("Other.note");
    let c = Connection::open(&path).unwrap();
    c.execute_batch("CREATE TABLE t(x); PRAGMA application_id = 1234;").unwrap();
    drop(c);
    assert_eq!(open_notebook(&path).unwrap_err().reason, FailureReason::NotANoteFile);
}

#[test]
fn fmt_garbage_and_truncated_files_fail_cleanly() {
    let (_d, path) = temp_path("Garbage.note");
    std::fs::write(&path, b"this is definitely not sqlite, just text pretending").unwrap();
    let r = open_notebook(&path).unwrap_err().reason;
    assert!(matches!(r, FailureReason::NotANoteFile | FailureReason::Corrupt), "{r:?}");

    let (_d2, good) = temp_path("Trunc.note");
    let store = create_notebook(&good, &Name::parse("T").unwrap()).unwrap();
    seed(&store);
    store.close().unwrap();
    let bytes = std::fs::read(&good).unwrap();
    std::fs::write(&good, &bytes[..bytes.len() / 2]).unwrap();
    let r = open_notebook(&good).unwrap_err().reason;
    assert!(matches!(r, FailureReason::Corrupt | FailureReason::NotANoteFile), "{r:?}");
}

#[test]
fn fmt_newer_version_opens_read_only_and_bytes_unchanged() {
    let (_d, path) = temp_path("Future.note");
    let store = create_notebook(&path, &Name::parse("F").unwrap()).unwrap();
    seed(&store);
    store.close().unwrap();
    Connection::open(&path).unwrap().pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION + 1).unwrap();
    let before = std::fs::read(&path).unwrap();

    let opened = open_notebook(&path).unwrap();
    assert_eq!(opened.mode, OpenMode::ReadOnlyVersionTooNew);
    assert!(opened.store.is_read_only());
    assert_eq!(opened.store.list_sections().unwrap().len(), 1, "still readable");
    let s = &opened.store.list_sections().unwrap()[0];
    assert_eq!(
        opened.store.rename_section(s.id, &Name::parse("changed").unwrap()),
        Err(notebook_app::StoreError::ReadOnly)
    );
    opened.store.close().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "file from the future must never be modified");
}

#[test]
fn fmt_second_open_is_locked() {
    let (_d, path) = temp_path("Lock.note");
    create_notebook(&path, &Name::parse("L").unwrap()).unwrap().close().unwrap();
    let first = open_notebook(&path).unwrap();
    let second = open_notebook(&path).unwrap_err();
    assert_eq!(second.reason, FailureReason::Locked);
    first.store.close().unwrap();
    assert!(open_notebook(&path).is_ok(), "lock released on close");
}

#[test]
fn sec_planted_trigger_is_rejected() {
    let (_d, path) = temp_path("Evil.note");
    create_notebook(&path, &Name::parse("E").unwrap()).unwrap().close().unwrap();
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TRIGGER evil AFTER INSERT ON page BEGIN DELETE FROM section; END;")
        .unwrap();
    assert_eq!(open_notebook(&path).unwrap_err().reason, FailureReason::Corrupt);
}

#[test]
fn sec_tampered_rows_are_reported_as_corrupt_not_panics() {
    let (_d, path) = temp_path("Tamper.note");
    let store = create_notebook(&path, &Name::parse("T").unwrap()).unwrap();
    let (s, p, _) = seed(&store);
    store.close().unwrap();
    let raw = Connection::open(&path).unwrap();
    raw.execute("UPDATE section SET name = ?1, color = 'url(javascript:x)'", ["\u{202E}evil"]).unwrap();
    raw.execute("UPDATE page SET sort_key = 'bad key!'", []).unwrap();
    drop(raw);

    let opened = open_notebook(&path).unwrap();
    assert!(matches!(opened.store.list_sections(), Err(notebook_app::StoreError::Corrupt(_))));
    assert!(matches!(opened.store.list_pages(s.id), Err(notebook_app::StoreError::Corrupt(_))));
    assert!(matches!(opened.store.get_page(p.id), Err(notebook_app::StoreError::Corrupt(_))));
}

#[test]
fn fmt_old_version_is_backed_up_then_migrated() {
    let (dir, path) = temp_path("Old.note");
    let store = create_notebook(&path, &Name::parse("Old").unwrap()).unwrap();
    seed(&store);
    store.close().unwrap();

    // Simulate a future build that knows schema v(N+1).
    let v = CURRENT_SCHEMA_VERSION;
    let next = Migration { from: v, sql: "ALTER TABLE page ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;" };
    // The file is already at v; only the new step is needed.
    let opened = open_with_migrations(&path, &[next], v + 1).unwrap();
    assert_eq!(opened.mode, OpenMode::ReadWrite);
    opened.store.close().unwrap();

    let raw = Connection::open(&path).unwrap();
    let ver: u32 = raw.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(ver, v + 1);
    raw.query_row("SELECT pinned FROM page LIMIT 1", [], |r| r.get::<_, i64>(0)).unwrap();
    assert!(dir.path().join(format!("Old.pre-v{v}.note")).is_file(), "backup kept");
}

#[test]
fn fmt_failed_migration_leaves_file_untouched() {
    let (_d, path) = temp_path("Bad.note");
    create_notebook(&path, &Name::parse("B").unwrap()).unwrap().close().unwrap();
    let v = CURRENT_SCHEMA_VERSION;
    let bad = Migration { from: v, sql: "ALTER TABLE page ADD COLUMN a INTEGER; THIS IS NOT SQL;" };
    let err = open_with_migrations(&path, &[bad], v + 1).unwrap_err();
    assert_eq!(err.reason, FailureReason::MigrationFailed);
    let raw = Connection::open(&path).unwrap();
    let ver: u32 = raw.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(ver, v, "transaction rolled back");
    assert!(raw.prepare("SELECT a FROM page").is_err(), "partial migration not applied");
}

#[test]
fn fmt_large_blob_is_chunked_and_roundtrips() {
    let nb = new_notebook();
    // 2.5 chunks of pseudo-random bytes.
    let len = CHUNK_SIZE * 2 + CHUNK_SIZE / 2;
    let bytes: Vec<u8> = (0..len).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
    let info = nb.put_blob(&bytes, "image/png", None, Timestamp(1)).unwrap();
    assert_eq!(info.byte_len, len as u64);
    assert_eq!(nb.get_blob(&info.hash).unwrap(), bytes);
}

#[test]
fn fmt_backup_snapshot_is_a_valid_note_file() {
    let nb = new_notebook();
    seed(&nb);
    let dir = TempDir::new().unwrap();
    let dest = dir.path().join("Backup.note");
    nb.backup_to(&dest).unwrap();
    let opened = open_notebook(&dest).unwrap();
    assert_eq!(opened.store.list_sections().unwrap().len(), 1);
}

#[test]
fn sec_search_with_hostile_queries_never_errors_on_real_fts() {
    let nb = new_notebook();
    seed(&nb);
    for q in ["\"", "persist\"", "NEAR(", "body:persist", "persist OR", "'); DROP TABLE page; --", "*persist", "\u{0}x"]
    {
        assert!(nb.search(q, 10).is_ok(), "{q:?}");
    }
    assert_eq!(nb.list_sections().unwrap().len(), 1, "no injection side effects");
    // Prefix search works for as-you-type.
    assert_eq!(nb.search("pers", 10).unwrap().len(), 1);
}

/// FMT-MIGRATE-v1: a real v1 file (as shipped in 0.1.0) upgrades to the current
/// schema, keeps its data and leaves a `.pre-v1.note` backup next to it.
#[test]
fn fmt_v1_file_upgrades_to_current_with_backup() {
    let (dir, path) = temp_path("Legacy.note");
    {
        let raw = Connection::open(&path).unwrap();
        raw.pragma_update(None, "application_id", APPLICATION_ID).unwrap();
        raw.execute_batch(notebook_storage_sqlite::MIGRATIONS[0].sql).unwrap();
        raw.execute_batch(
            "INSERT INTO meta VALUES ('name','Legacy'),('notebook_id','01a220de-3b45-7564-bbe5-1d2206cbfe0d');
             INSERT INTO section (id, name, color, sort_key) VALUES ('01a220de-3b44-70d6-92a4-06b4d9bb32f1','Quick Notes','#7B68EE','V');
             PRAGMA user_version = 1;",
        )
        .unwrap();
    }
    let opened = open_notebook(&path).unwrap();
    assert_eq!(opened.mode, OpenMode::ReadWrite);
    assert_eq!(opened.store.list_sections().unwrap().len(), 1, "data preserved");
    assert_eq!(opened.store.notebook_name().unwrap(), "Legacy");
    opened.store.close().unwrap();
    let ver: u32 = Connection::open(&path).unwrap().pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(ver, CURRENT_SCHEMA_VERSION);
    assert!(dir.path().join("Legacy.pre-v1.note").is_file());
}

#[test]
fn fmt_peek_id_is_read_only_and_rejects_foreign_files() {
    let (_d, path) = temp_path("Peek.note");
    let store = create_notebook(&path, &Name::parse("P").unwrap()).unwrap();
    let id = store.notebook_id().unwrap().to_string();
    store.close().unwrap();
    let before = std::fs::read(&path).unwrap();
    assert_eq!(notebook_storage_sqlite::peek_notebook_id(&path), Some(id));
    assert_eq!(std::fs::read(&path).unwrap(), before, "peeking never writes");
    let (_d2, other) = temp_path("Other.note");
    std::fs::write(&other, b"not sqlite").unwrap();
    assert_eq!(notebook_storage_sqlite::peek_notebook_id(&other), None);
}

#[test]
fn fmt_pre_migration_backup_goes_to_requested_dir() {
    let (dir, path) = temp_path("Mig.note");
    {
        let raw = Connection::open(&path).unwrap();
        raw.pragma_update(None, "application_id", APPLICATION_ID).unwrap();
        raw.execute_batch(notebook_storage_sqlite::MIGRATIONS[0].sql).unwrap();
        raw.execute_batch("INSERT INTO meta VALUES ('name','M'),('notebook_id','01a220de-3b45-7564-bbe5-1d2206cbfe0d'); PRAGMA user_version = 1;").unwrap();
    }
    let backups = dir.path().join("Backups");
    notebook_storage_sqlite::open_notebook_in(&path, Some(&backups)).unwrap().store.close().unwrap();
    assert!(backups.join("Mig.pre-v1.note").is_file());
    assert!(!dir.path().join("Mig.pre-v1.note").exists(), "nothing left next to the notebook");
}

mod fuzz {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]
        /// FUZZ-OPEN: arbitrary bytes — and a real file with random bytes flipped — never panic.
        #[test]
        fn fuzz_open_random_or_damaged_files_never_panics(junk in prop::collection::vec(any::<u8>(), 0..4096), flips in prop::collection::vec((any::<usize>(), any::<u8>()), 1..16)) {
            let (_d, path) = temp_path("Fuzz.note");
            std::fs::write(&path, &junk).unwrap();
            let _ = open_notebook(&path);

            let (_d2, good) = temp_path("Flip.note");
            let s = create_notebook(&good, &Name::parse("F").unwrap()).unwrap();
            seed(&s);
            s.close().unwrap();
            let mut bytes = std::fs::read(&good).unwrap();
            for (i, b) in flips {
                let n = bytes.len();
                if let Some(x) = bytes.get_mut(i % n) { *x ^= b | 1; }
            }
            std::fs::write(&good, &bytes).unwrap();
            if let Ok(o) = open_notebook(&good) {
                // Whatever survived must read back as data or as a clean error — never a panic.
                if let Ok(secs) = o.store.list_sections() {
                    for s in secs { let _ = o.store.list_pages(s.id); }
                }
                let _ = o.store.search("persist", 5);
            }
        }
    }
}
