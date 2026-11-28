//! `settings.json`: small, atomic, versioned, tolerant of corruption.

use notebook_domain::machines::theme::ThemeMode;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use thiserror::Error;
use tracing::{info, warn};

/// Larger files are treated as corrupt (DoS guard; real settings are < 10 KB).
pub const MAX_SETTINGS_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub version: u32,
    pub theme: ThemeMode,
    /// Notebooks open in the navigation pane, in display order.
    pub open_notebooks: Vec<PathBuf>,
    pub last_notebook: Option<PathBuf>,
    /// Most-recently opened notebooks, newest first (File → Open recent).
    pub recent: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { version: 1, theme: ThemeMode::System, open_notebooks: vec![], last_notebook: None, recent: vec![] }
    }
}

pub const MAX_RECENT: usize = 10;

impl Settings {
    /// Record `path` as open + most recent (deduplicated, bounded).
    pub fn remember_open(&mut self, path: &Path) {
        if !self.open_notebooks.iter().any(|p| p == path) {
            self.open_notebooks.push(path.to_path_buf());
        }
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(MAX_RECENT);
        self.last_notebook = Some(path.to_path_buf());
    }

    pub fn forget_open(&mut self, path: &Path) {
        self.open_notebooks.retain(|p| p != path);
        if self.last_notebook.as_deref() == Some(path) {
            self.last_notebook = self.open_notebooks.first().cloned();
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum LoadOutcome {
    Loaded(Settings),
    /// First run.
    Missing,
    /// Unreadable/invalid: the bad file was moved aside to `backup`.
    Corrupt {
        backup: Option<PathBuf>,
    },
}

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("settings I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("settings serialisation failed: {0}")]
    Json(#[from] serde_json::Error),
}

pub struct SettingsStore {
    path: PathBuf,
    /// Serialises writers: concurrent saves would otherwise share one temp file.
    write_lock: std::sync::Mutex<()>,
}

impl SettingsStore {
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path, write_lock: std::sync::Mutex::new(()) }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> LoadOutcome {
        let meta = match std::fs::metadata(&self.path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return LoadOutcome::Missing,
            Err(e) => {
                warn!(error = %e, "settings unreadable");
                return self.quarantine();
            }
        };
        if meta.len() > MAX_SETTINGS_BYTES {
            warn!(bytes = meta.len(), "settings file too large");
            return self.quarantine();
        }
        match std::fs::read(&self.path).map_err(SettingsError::from).and_then(|b| Ok(serde_json::from_slice(&b)?)) {
            Ok(s) => LoadOutcome::Loaded(s),
            Err(e) => {
                warn!(error = %e, "settings corrupt");
                self.quarantine()
            }
        }
    }

    /// Keep the broken file for diagnosis instead of overwriting it.
    fn quarantine(&self) -> LoadOutcome {
        let backup = self.path.with_extension("json.bak");
        match std::fs::rename(&self.path, &backup) {
            Ok(()) => LoadOutcome::Corrupt { backup: Some(backup) },
            Err(_) => LoadOutcome::Corrupt { backup: None },
        }
    }

    /// Atomic write: temp file in the same directory, fsync, then rename over.
    /// A crash mid-write leaves either the old or the new file — never half of one.
    pub fn save(&self, s: &Settings) -> Result<(), SettingsError> {
        use std::io::Write;
        let _guard = self.write_lock.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(&serde_json::to_vec_pretty(s)?)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, &self.path)?;
        info!("settings saved");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, SettingsStore) {
        let d = tempfile::tempdir().unwrap();
        let s = SettingsStore::new(d.path().join("Notebook").join("settings.json"));
        (d, s)
    }

    #[test]
    fn plat_settings_missing_then_roundtrip() {
        let (_d, st) = store();
        assert_eq!(st.load(), LoadOutcome::Missing);
        let s = Settings { theme: ThemeMode::Dark, last_notebook: Some("x.note".into()), ..Settings::default() };
        st.save(&s).unwrap();
        assert_eq!(st.load(), LoadOutcome::Loaded(s));
        assert!(!st.path().with_extension("json.tmp").exists(), "temp file cleaned up");
    }

    #[test]
    fn plat_corrupt_settings_are_quarantined_not_lost() {
        let (_d, st) = store();
        std::fs::create_dir_all(st.path().parent().unwrap()).unwrap();
        std::fs::write(st.path(), b"{ not json").unwrap();
        let LoadOutcome::Corrupt { backup: Some(b) } = st.load() else { panic!("expected corrupt") };
        assert_eq!(std::fs::read(b).unwrap(), b"{ not json");
        assert_eq!(st.load(), LoadOutcome::Missing);
    }

    #[test]
    fn plat_unknown_and_missing_fields_use_defaults() {
        let (_d, st) = store();
        std::fs::create_dir_all(st.path().parent().unwrap()).unwrap();
        std::fs::write(st.path(), br#"{"theme":"light","futureField":42}"#).unwrap();
        let LoadOutcome::Loaded(s) = st.load() else { panic!() };
        assert_eq!(s.theme, ThemeMode::Light);
        assert!(s.open_notebooks.is_empty());
    }

    #[test]
    fn sec_oversized_settings_rejected() {
        let (_d, st) = store();
        std::fs::create_dir_all(st.path().parent().unwrap()).unwrap();
        std::fs::write(st.path(), vec![b' '; (MAX_SETTINGS_BYTES + 1) as usize]).unwrap();
        assert!(matches!(st.load(), LoadOutcome::Corrupt { .. }));
    }
}

#[cfg(test)]
mod recent_tests {
    use super::*;

    #[test]
    fn plat_recent_list_is_deduplicated_and_bounded() {
        let mut s = Settings::default();
        for i in 0..15 {
            s.remember_open(Path::new(&format!("n{i}.note")));
        }
        s.remember_open(Path::new("n3.note"));
        assert_eq!(s.recent.len(), MAX_RECENT);
        assert_eq!(s.recent[0], PathBuf::from("n3.note"));
        assert_eq!(s.open_notebooks.len(), 15);
        s.forget_open(Path::new("n3.note"));
        assert_eq!(s.last_notebook, Some(PathBuf::from("n0.note")));
        assert!(!s.open_notebooks.contains(&PathBuf::from("n3.note")));
    }
}

#[cfg(test)]
mod concurrency_tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn plat_concurrent_saves_never_corrupt_settings() {
        let d = tempfile::tempdir().unwrap();
        let st = Arc::new(SettingsStore::new(d.path().join("settings.json")));
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let st = st.clone();
                std::thread::spawn(move || {
                    for j in 0..25 {
                        let s =
                            Settings { last_notebook: Some(format!("n{i}-{j}.note").into()), ..Settings::default() };
                        st.save(&s).unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert!(matches!(st.load(), LoadOutcome::Loaded(_)), "file must always be complete JSON");
    }
}
