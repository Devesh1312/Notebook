//! Process-wide application state, managed by Tauri.

use crate::actor::{lock, NotebookActor, NotebookInfo};
use crate::error::ApiError;
use notebook_app::TracedMachine;
use notebook_domain::machines::lifecycle::{AppLifecycle, LifecycleState};
use notebook_domain::machines::theme::{Theme, ThemeMode, ThemeState};
use notebook_platform::{AppPaths, Settings, SettingsStore};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tracing::error;

pub struct AppState {
    pub paths: AppPaths,
    pub settings_store: SettingsStore,
    pub settings: Mutex<Settings>,
    pub lifecycle: Mutex<TracedMachine<AppLifecycle>>,
    pub theme: Mutex<TracedMachine<Theme>>,
    notebooks: Mutex<Vec<Arc<NotebookActor>>>,
    /// Problems from startup / external opens, shown once by the UI.
    pub notices: Mutex<Vec<ApiError>>,
    /// Notebook the UI should select next (e.g. after a double-click in Explorer).
    pub focus_request: Mutex<Option<String>>,
    /// Shutdown handshake: the UI acknowledges once it has saved pending edits.
    pub flush_ack: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    /// Isolated instance (NOTEBOOK_DATA_DIR): no single-instance, no window-state plugin.
    pub isolated: bool,
}

/// Paths compare case-insensitively on Windows; canonicalise when possible.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
    if cfg!(windows) {
        ca.to_string_lossy().to_lowercase() == cb.to_string_lossy().to_lowercase()
    } else {
        ca == cb
    }
}

impl AppState {
    pub fn new(paths: AppPaths, isolated: bool) -> Self {
        Self {
            settings_store: SettingsStore::new(paths.settings_file.clone()),
            paths,
            settings: Mutex::new(Settings::default()),
            lifecycle: Mutex::new(TracedMachine::new(LifecycleState::Starting, "app")),
            theme: Mutex::new(TracedMachine::new(ThemeState { mode: ThemeMode::System, system: None }, "main")),
            notebooks: Mutex::new(vec![]),
            notices: Mutex::new(vec![]),
            focus_request: Mutex::new(None),
            flush_ack: Mutex::new(None),
            isolated,
        }
    }

    pub fn notebook(&self, id: &str) -> Result<Arc<NotebookActor>, ApiError> {
        lock(&self.notebooks).iter().find(|n| n.id() == id).cloned().ok_or_else(ApiError::no_notebook)
    }

    pub fn all_notebooks(&self) -> Vec<Arc<NotebookActor>> {
        lock(&self.notebooks).clone()
    }

    pub fn infos(&self) -> Vec<NotebookInfo> {
        lock(&self.notebooks).iter().map(|n| n.info()).collect()
    }

    pub fn find_by_path(&self, path: &Path) -> Option<Arc<NotebookActor>> {
        lock(&self.notebooks).iter().find(|n| same_file(&n.info().path, path)).cloned()
    }

    pub fn find_by_id(&self, id: &str) -> Option<Arc<NotebookActor>> {
        lock(&self.notebooks).iter().find(|n| n.id() == id).cloned()
    }

    pub fn add_notebook(&self, actor: NotebookActor) -> Arc<NotebookActor> {
        let a = Arc::new(actor);
        lock(&self.notebooks).push(a.clone());
        a
    }

    /// Remove from the open list, flush and close it.
    pub fn close_notebook(&self, id: &str) -> Option<PathBuf> {
        let removed = {
            let mut v = lock(&self.notebooks);
            let pos = v.iter().position(|n| n.id() == id)?;
            v.remove(pos)
        };
        let path = removed.info().path;
        removed.shutdown(Duration::from_secs(5));
        Some(path)
    }

    pub fn take_all_notebooks(&self) -> Vec<Arc<NotebookActor>> {
        std::mem::take(&mut *lock(&self.notebooks))
    }

    pub fn push_notice(&self, e: ApiError) {
        lock(&self.notices).push(e);
    }

    /// Persist settings; failures are logged, never fatal.
    pub fn save_settings(&self) {
        let snapshot = lock(&self.settings).clone();
        if let Err(e) = self.settings_store.save(&snapshot) {
            error!(error = %e, "could not save settings");
        }
    }
}
