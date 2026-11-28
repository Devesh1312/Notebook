//! Platform adapters. Everything OS-specific lives here behind small types/traits,
//! so porting to macOS/Linux means touching only this crate.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]

pub mod backup;
pub mod filename;
pub mod logging;
pub mod paths;
pub mod settings;

pub use paths::{folders_from_env, AppPaths, KnownFolders, RootedFolders, SystemFolders, DATA_DIR_ENV};
pub use settings::{LoadOutcome, Settings, SettingsStore};
