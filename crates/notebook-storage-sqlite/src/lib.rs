//! The `.note` file format.
//!
//! A `.note` file is a single SQLite database (rollback journal, so no sidecar
//! files at rest) identified by `PRAGMA application_id = 0x4E4F5445` ("NOTE")
//! and versioned with `PRAGMA user_version`. See `docs/note-format.md`.
//!
//! **Every opened file is treated as untrusted input**: identity, schema
//! version, integrity and schema objects are verified before use, the schema
//! is marked untrusted, and every row is re-validated into domain types.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]

mod error;
mod open;
mod schema;
mod store;

pub use open::{
    create_notebook, open_notebook, open_notebook_in, open_with_migrations, peek_notebook_id, OpenError, OpenedNotebook,
};
pub use schema::{Migration, APPLICATION_ID, CHUNK_SIZE, MIGRATIONS, NOTE_EXTENSION};
pub use store::SqliteNotebook;
