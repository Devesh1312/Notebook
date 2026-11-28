//! Maps SQLite errors to port-level `StoreError`s.

use notebook_app::StoreError;
use rusqlite::ErrorCode;

pub fn map(e: rusqlite::Error) -> StoreError {
    match &e {
        rusqlite::Error::SqliteFailure(f, _) => match f.code {
            ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase => StoreError::Corrupt(e.to_string()),
            ErrorCode::ReadOnly => StoreError::ReadOnly,
            ErrorCode::ConstraintViolation => StoreError::Invalid(e.to_string()),
            _ => StoreError::Io(e.to_string()),
        },
        rusqlite::Error::QueryReturnedNoRows => StoreError::NotFound("row"),
        _ => StoreError::Io(e.to_string()),
    }
}

/// A stored value failed domain validation — the file was tampered with or is corrupt.
pub fn corrupt(what: &str) -> StoreError {
    StoreError::Corrupt(format!("invalid {what} in file"))
}

pub trait SqlResultExt<T> {
    fn store(self) -> Result<T, StoreError>;
}

impl<T> SqlResultExt<T> for rusqlite::Result<T> {
    fn store(self) -> Result<T, StoreError> {
        self.map_err(map)
    }
}
