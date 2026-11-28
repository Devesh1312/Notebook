//! Test support: fakes for every port and the shared contract suite.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

pub mod contract;
pub mod memory;

use notebook_app::Clock;
use notebook_domain::Timestamp;
use std::cell::Cell;

/// Manually-advanced clock.
#[derive(Default)]
pub struct FakeClock(Cell<i64>);

impl FakeClock {
    #[must_use]
    pub fn at(ms: i64) -> Self {
        Self(Cell::new(ms))
    }

    pub fn advance(&self, ms: i64) {
        self.0.set(self.0.get() + ms);
    }

    pub fn set(&self, ms: i64) {
        self.0.set(ms);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.get())
    }
}

/// Minimal valid ProseMirror document containing `text`.
#[must_use]
pub fn doc(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!(r#"{{"type":"doc","content":[{{"type":"paragraph","content":[{{"type":"text","text":"{escaped}"}}]}}]}}"#)
}
