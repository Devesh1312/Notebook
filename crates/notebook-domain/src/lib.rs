//! Notebook domain layer.
//!
//! Pure business rules only: no file system, no clock, no UI. Everything here is
//! deterministic and therefore exhaustively testable. Adapters (storage, platform,
//! UI) depend on this crate — never the other way round (Dependency Inversion).
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]

pub mod entities;
pub mod ids;
pub mod machines;
pub mod name;
pub mod sort_key;
pub mod time;

pub use entities::{Container, ContainerKind, Page, Section, SectionGroup, MAX_PAGE_LEVEL};
pub use ids::{ContainerId, NotebookId, PageId, SectionGroupId, SectionId};
pub use name::{Name, NameError};
pub use sort_key::{SortKey, SortKeyError};
pub use time::Timestamp;
