//! Application layer: use cases orchestrating the domain through *ports*.
//!
//! Ports are small, role-specific traits (Interface Segregation). Adapters in
//! other crates implement them; the composition root wires concrete types in
//! (Dependency Inversion). Services hold their collaborators as fields
//! (composition), never via inheritance.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]

pub mod content;
pub mod ports;
pub mod redact;
pub mod runner;
pub mod services;

pub use ports::*;
pub use runner::TracedMachine;
