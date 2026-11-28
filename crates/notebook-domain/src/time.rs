//! Time as a value. The domain never reads the system clock; callers pass
//! timestamps in (via the `Clock` port), which keeps logic deterministic.

use serde::{Deserialize, Serialize};

/// Milliseconds since the Unix epoch (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Timestamp(pub i64);

impl Timestamp {
    pub const MS_PER_DAY: i64 = 24 * 60 * 60 * 1000;

    #[must_use]
    pub const fn millis(self) -> i64 {
        self.0
    }

    /// Saturating add so hostile/corrupt timestamps can never overflow.
    #[must_use]
    pub const fn plus_millis(self, ms: i64) -> Self {
        Self(self.0.saturating_add(ms))
    }

    #[must_use]
    pub const fn millis_since(self, earlier: Self) -> i64 {
        self.0.saturating_sub(earlier.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dom_time_saturates_instead_of_overflowing() {
        assert_eq!(Timestamp(i64::MAX).plus_millis(10), Timestamp(i64::MAX));
        assert_eq!(Timestamp(i64::MIN).millis_since(Timestamp(1)), i64::MIN);
    }
}
