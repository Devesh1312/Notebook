//! Where Notebook keeps things.
//!
//! | What | Windows default |
//! |---|---|
//! | Notebooks (`.note`) | `Documents\Notebook\` (follows OneDrive redirection) |
//! | Backups | `Documents\Notebook\Backups\` |
//! | Settings | `%APPDATA%\Notebook\settings.json` |
//! | Logs | `%LOCALAPPDATA%\Notebook\logs\` |
//! | Crash journal | `%LOCALAPPDATA%\Notebook\recovery\` |

use std::path::PathBuf;

pub const APP_DIR: &str = "Notebook";

/// OS known-folder lookup (port). Faked in tests.
pub trait KnownFolders {
    fn documents(&self) -> Option<PathBuf>;
    fn home(&self) -> Option<PathBuf>;
    fn config(&self) -> Option<PathBuf>;
    fn local_data(&self) -> Option<PathBuf>;
}

/// Real implementation. On Windows `dirs` calls `SHGetKnownFolderPath`, which
/// returns the *redirected* Documents folder (e.g. OneDrive) when applicable.
pub struct SystemFolders;

impl KnownFolders for SystemFolders {
    fn documents(&self) -> Option<PathBuf> {
        dirs::document_dir()
    }
    fn home(&self) -> Option<PathBuf> {
        dirs::home_dir()
    }
    fn config(&self) -> Option<PathBuf> {
        dirs::config_dir()
    }
    fn local_data(&self) -> Option<PathBuf> {
        dirs::data_local_dir()
    }
}

/// Every folder under one root (tests, portable installs): set `NOTEBOOK_DATA_DIR`.
pub struct RootedFolders {
    root: PathBuf,
}

impl RootedFolders {
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
}

impl KnownFolders for RootedFolders {
    fn documents(&self) -> Option<PathBuf> {
        Some(self.root.join("Documents"))
    }
    fn home(&self) -> Option<PathBuf> {
        Some(self.root.clone())
    }
    fn config(&self) -> Option<PathBuf> {
        Some(self.root.join("AppData"))
    }
    fn local_data(&self) -> Option<PathBuf> {
        Some(self.root.join("LocalAppData"))
    }
}

/// Environment variable that relocates all app data (used by end-to-end tests).
pub const DATA_DIR_ENV: &str = "NOTEBOOK_DATA_DIR";

/// The folders to use: `NOTEBOOK_DATA_DIR` if set (isolated), otherwise the OS ones.
#[must_use]
pub fn folders_from_env() -> (Box<dyn KnownFolders>, bool) {
    match std::env::var_os(DATA_DIR_ENV).filter(|v| !v.is_empty()) {
        Some(root) => (Box::new(RootedFolders::new(PathBuf::from(root))), true),
        None => (Box::new(SystemFolders), false),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub notebooks: PathBuf,
    pub backups: PathBuf,
    pub settings_file: PathBuf,
    pub logs: PathBuf,
    pub recovery: PathBuf,
}

impl AppPaths {
    /// Resolve with graceful fallbacks: Documents → ~/Documents → current dir.
    pub fn resolve(k: &dyn KnownFolders) -> Self {
        let documents =
            k.documents().or_else(|| k.home().map(|h| h.join("Documents"))).unwrap_or_else(|| PathBuf::from("."));
        let config = k.config().unwrap_or_else(|| documents.clone());
        let local = k.local_data().unwrap_or_else(|| config.clone());
        let notebooks = documents.join(APP_DIR);
        Self {
            backups: notebooks.join("Backups"),
            notebooks,
            settings_file: config.join(APP_DIR).join("settings.json"),
            logs: local.join(APP_DIR).join("logs"),
            recovery: local.join(APP_DIR).join("recovery"),
        }
    }

    /// Create every directory we own. Errors are returned, not swallowed.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        for d in [&self.notebooks, &self.backups, &self.logs, &self.recovery] {
            std::fs::create_dir_all(d)?;
        }
        if let Some(parent) = self.settings_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        docs: Option<&'static str>,
        home: Option<&'static str>,
    }
    impl KnownFolders for Fake {
        fn documents(&self) -> Option<PathBuf> {
            self.docs.map(PathBuf::from)
        }
        fn home(&self) -> Option<PathBuf> {
            self.home.map(PathBuf::from)
        }
        fn config(&self) -> Option<PathBuf> {
            Some(PathBuf::from("/cfg"))
        }
        fn local_data(&self) -> Option<PathBuf> {
            Some(PathBuf::from("/local"))
        }
    }

    #[test]
    fn plat_notebooks_default_to_documents_notebook() {
        let p = AppPaths::resolve(&Fake { docs: Some("/OneDrive/Documents"), home: Some("/home") });
        assert_eq!(p.notebooks, PathBuf::from("/OneDrive/Documents/Notebook"));
        assert_eq!(p.backups, PathBuf::from("/OneDrive/Documents/Notebook/Backups"));
        assert_eq!(p.settings_file, PathBuf::from("/cfg/Notebook/settings.json"));
        assert_eq!(p.logs, PathBuf::from("/local/Notebook/logs"));
    }

    #[test]
    fn plat_falls_back_to_home_documents() {
        let p = AppPaths::resolve(&Fake { docs: None, home: Some("/home/u") });
        assert_eq!(p.notebooks, PathBuf::from("/home/u/Documents/Notebook"));
    }

    #[test]
    fn plat_rooted_folders_keep_everything_under_root() {
        let p = AppPaths::resolve(&RootedFolders::new(PathBuf::from("/t")));
        for d in [&p.notebooks, &p.backups, &p.settings_file, &p.logs, &p.recovery] {
            assert!(d.starts_with("/t"), "{d:?}");
        }
    }

    #[test]
    fn plat_real_system_folders_resolve() {
        let p = AppPaths::resolve(&SystemFolders);
        assert!(p.notebooks.ends_with("Notebook"));
    }
}
