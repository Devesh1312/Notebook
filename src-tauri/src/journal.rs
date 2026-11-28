//! Crash journal (part of autosave machine #3).
//!
//! When a save fails — or before the app knows a save succeeded — the UI writes
//! the container's latest content here. On the next load of that page the
//! journal is offered back (and saved), so a crash or a full disk never loses
//! typing. Files: `%LOCALAPPDATA%\Notebook\recovery\<container-uuid>.json`.

use crate::dto::SaveContainerIn;
use crate::error::ApiError;
use notebook_domain::ContainerId;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tracing::warn;

const MAX_ENTRY_BYTES: usize = 40 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub id: String,
    pub page_id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub z: i32,
    pub content: String,
}

impl From<&SaveContainerIn> for JournalEntry {
    fn from(s: &SaveContainerIn) -> Self {
        Self {
            id: s.id.clone(),
            page_id: s.page_id.clone(),
            x: s.x,
            y: s.y,
            width: s.width,
            z: s.z,
            content: s.content.clone(),
        }
    }
}

/// Only a parsed UUID becomes a file name: no traversal possible.
fn entry_path(dir: &Path, id: &str) -> Result<PathBuf, ApiError> {
    let id: ContainerId = id.parse().map_err(|_| ApiError::invalid_id("container"))?;
    Ok(dir.join(format!("{id}.json")))
}

pub fn write(dir: &Path, e: &JournalEntry) -> Result<(), ApiError> {
    if e.content.len() > MAX_ENTRY_BYTES {
        return Err(ApiError::new("invalid", "Content too large for the recovery journal."));
    }
    let path = entry_path(dir, &e.id)?;
    let tmp = path.with_extension("tmp");
    let bytes = serde_json::to_vec(e).map_err(|_| ApiError::internal("journal encode"))?;
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&tmp, bytes))
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|err| {
            warn!(error = %err, "journal write failed");
            ApiError::new("io", "Could not write the recovery journal.")
        })
}

pub fn clear(dir: &Path, id: &str) -> Result<(), ApiError> {
    let path = entry_path(dir, id)?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => {
            warn!(error = %e, "journal clear failed");
            Ok(())
        }
    }
}

/// All journal entries for `page_id`.
pub fn for_page(dir: &Path, page_id: &str) -> Vec<JournalEntry> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    rd.filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() as usize <= MAX_ENTRY_BYTES * 2))
        .filter_map(|p| std::fs::read(&p).ok())
        .filter_map(|b| serde_json::from_slice::<JournalEntry>(&b).ok())
        .filter(|e| e.page_id == page_id && e.id.parse::<ContainerId>().is_ok())
        .collect()
}

/// Delete journal files older than `max_age` (pages deleted since, or abandoned work).
pub fn prune(dir: &Path, max_age: std::time::Duration) -> usize {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let now = std::time::SystemTime::now();
    let mut removed = 0;
    for e in rd.filter_map(Result::ok) {
        let p = e.path();
        let is_journal = p.extension().is_some_and(|x| x == "json" || x == "tmp");
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > max_age);
        if is_journal && old && std::fs::remove_file(&p).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn entry(id: &str, page: &str) -> JournalEntry {
        JournalEntry { id: id.into(), page_id: page.into(), x: 1.0, y: 2.0, width: 300.0, z: 0, content: "{}".into() }
    }

    #[test]
    fn journal_roundtrip_and_clear() {
        let d = tempfile::tempdir().unwrap();
        let id = ContainerId::new().to_string();
        write(d.path(), &entry(&id, "p1")).unwrap();
        write(d.path(), &entry(&ContainerId::new().to_string(), "p2")).unwrap();
        assert_eq!(for_page(d.path(), "p1"), vec![entry(&id, "p1")]);
        clear(d.path(), &id).unwrap();
        assert!(for_page(d.path(), "p1").is_empty());
        clear(d.path(), &id).unwrap(); // idempotent
    }

    #[test]
    fn journal_prune_removes_only_old_journal_files() {
        let d = tempfile::tempdir().unwrap();
        let id = ContainerId::new().to_string();
        write(d.path(), &entry(&id, "p")).unwrap();
        std::fs::write(d.path().join("keep.txt"), b"x").unwrap();
        assert_eq!(prune(d.path(), std::time::Duration::from_secs(3600)), 0, "fresh entries kept");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 86_400);
        std::fs::File::options()
            .write(true)
            .open(d.path().join(format!("{id}.json")))
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert_eq!(prune(d.path(), std::time::Duration::from_secs(30 * 86_400)), 1);
        assert!(d.path().join("keep.txt").exists());
    }

    #[test]
    fn sec_journal_ids_cannot_traverse() {
        let d = tempfile::tempdir().unwrap();
        assert!(write(d.path(), &entry("..\\..\\evil", "p")).is_err());
        assert!(clear(d.path(), "../x").is_err());
    }
}
