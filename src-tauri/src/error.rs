//! The single error shape the UI sees: a stable machine-readable `code` and a
//! human-readable `message`. Internal details go to the log, not the UI.

use notebook_app::StoreError;
use notebook_domain::machines::session::FailureReason;
use notebook_storage_sqlite::OpenError;
use serde::Serialize;
use tracing::warn;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code}: {message}")]
pub struct ApiError {
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }

    pub fn no_notebook() -> Self {
        Self::new("no_notebook", "No notebook is open.")
    }

    pub fn invalid_id(what: &str) -> Self {
        Self::new("invalid", format!("Invalid {what} id."))
    }

    /// Prefix the message with the file it concerns.
    #[must_use]
    pub fn about(mut self, file: &str) -> Self {
        self.message = format!("{file}: {}", self.message);
        self
    }

    pub fn internal(what: &str) -> Self {
        Self::new("internal", format!("Something went wrong ({what}). Details are in the log."))
    }
}

impl From<StoreError> for ApiError {
    fn from(e: StoreError) -> Self {
        let api = match &e {
            StoreError::NotFound(what) => Self::new("not_found", format!("The {what} no longer exists.")),
            StoreError::Conflict { .. } => {
                Self::new("conflict", "This item was changed elsewhere. Reload to see the latest version.")
            }
            StoreError::Invalid(msg) => Self::new("invalid", msg.clone()),
            StoreError::ReadOnly => Self::new(
                "read_only",
                "This notebook was created by a newer version of Notebook and is open read-only.",
            ),
            StoreError::Corrupt(_) => Self::new(
                "corrupt",
                "Part of this notebook is damaged. Restore it from a backup in Documents\\Notebook\\Backups.",
            ),
            StoreError::Io(_) => Self::new("io", "The notebook file could not be read or written."),
        };
        warn!(error = %e, code = api.code, "store error returned to UI");
        api
    }
}

impl From<OpenError> for ApiError {
    fn from(e: OpenError) -> Self {
        let (code, message) = match e.reason {
            FailureReason::NotFound => {
                ("open_not_found", "The notebook file could not be found. It may have been moved or deleted.")
            }
            FailureReason::AccessDenied => ("open_access_denied", "Windows denied access to the notebook file."),
            FailureReason::Locked => ("open_locked", "This notebook is already open in another Notebook window."),
            FailureReason::NotANoteFile => ("open_not_note", "This file is not a Notebook (.note) file."),
            FailureReason::Corrupt => ("open_corrupt", "The notebook file is damaged and cannot be opened safely."),
            FailureReason::MigrationFailed => {
                ("open_migration_failed", "The notebook could not be upgraded. The original file was left unchanged.")
            }
        };
        warn!(reason = ?e.reason, detail = %e.detail, "open error returned to UI");
        Self::new(code, message)
    }
}
