//! Fractional ordering keys (LexoRank-style).
//!
//! Every sibling has a string key; lexicographic order == display order. To move
//! an item between two neighbours we generate a key strictly between theirs, so a
//! reorder touches exactly one row instead of renumbering the whole list.
//!
//! Keys are base-62 fractions (`0-9A-Za-z`, which is ASCII-ascending) that never
//! end in the zero digit, guaranteeing a key always exists between any two keys.

use serde::{Deserialize, Serialize};
use thiserror::Error;

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const BASE: u8 = 62;
/// Hostile files could hold absurd keys; cap to keep memory/CPU bounded.
pub const MAX_KEY_LEN: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SortKeyError {
    #[error("sort key is empty")]
    Empty,
    #[error("sort key contains an invalid character")]
    InvalidChar,
    #[error("sort key must not end with the zero digit")]
    TrailingZero,
    #[error("sort key is too long")]
    TooLong,
    #[error("lower bound must be strictly less than upper bound")]
    OutOfOrder,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SortKey(String);

impl SortKey {
    pub fn parse(raw: &str) -> Result<Self, SortKeyError> {
        if raw.is_empty() {
            return Err(SortKeyError::Empty);
        }
        if raw.len() > MAX_KEY_LEN {
            return Err(SortKeyError::TooLong);
        }
        if !raw.bytes().all(|b| DIGITS.contains(&b)) {
            return Err(SortKeyError::InvalidChar);
        }
        if raw.ends_with('0') {
            return Err(SortKeyError::TrailingZero);
        }
        Ok(Self(raw.to_owned()))
    }

    /// Key for the first item of an empty list.
    #[must_use]
    pub fn first() -> Self {
        Self("V".to_owned()) // midpoint of the digit range
    }

    /// Generate a key strictly between `lower` and `upper` (either may be open).
    pub fn between(lower: Option<&Self>, upper: Option<&Self>) -> Result<Self, SortKeyError> {
        if let (Some(a), Some(b)) = (lower, upper) {
            if a >= b {
                return Err(SortKeyError::OutOfOrder);
            }
        }
        let a = lower.map(|k| to_digits(&k.0)).unwrap_or_default();
        let b = upper.map(|k| to_digits(&k.0));
        let mid = midpoint(&a, b.as_deref());
        let s: String = mid.iter().filter_map(|&d| DIGITS.get(usize::from(d)).map(|&c| char::from(c))).collect();
        if s.len() > MAX_KEY_LEN {
            return Err(SortKeyError::TooLong);
        }
        Ok(Self(s))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SortKey {
    type Error = SortKeyError;
    fn try_from(v: String) -> Result<Self, Self::Error> {
        Self::parse(&v)
    }
}

impl From<SortKey> for String {
    fn from(k: SortKey) -> Self {
        k.0
    }
}

fn to_digits(s: &str) -> Vec<u8> {
    s.bytes().filter_map(|b| DIGITS.iter().position(|&d| d == b).and_then(|p| u8::try_from(p).ok())).collect()
}

/// Midpoint of two base-62 fractions `0.a` and `0.b` (b = None means 1.0).
/// Precondition: a < b, neither has trailing zeros.
fn midpoint(a: &[u8], b: Option<&[u8]>) -> Vec<u8> {
    let digit_at = |v: &[u8], i: usize| v.get(i).copied().unwrap_or(0);

    if let Some(b) = b {
        // Skip the common prefix (treating missing digits of `a` as 0).
        let mut n = 0;
        while n < b.len() && digit_at(a, n) == digit_at(b, n) {
            n += 1;
        }
        if n > 0 {
            let mut out = b.get(..n).map(<[u8]>::to_vec).unwrap_or_default();
            let rest_a = a.get(n..).unwrap_or(&[]);
            let rest_b = b.get(n..).unwrap_or(&[]);
            out.extend(midpoint(rest_a, Some(rest_b)));
            return out;
        }
    }

    let da = digit_at(a, 0);
    let db = b.map_or(BASE, |b| digit_at(b, 0));
    if db - da > 1 {
        // Room for a digit strictly between: round half-up like the reference algorithm.
        return vec![da + (db - da).div_ceil(2)];
    }
    // Adjacent first digits.
    if let Some(b) = b {
        if b.len() > 1 {
            return vec![db];
        }
    }
    let mut out = vec![da];
    out.extend(midpoint(a.get(1..).unwrap_or(&[]), None));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn k(s: &str) -> SortKey {
        SortKey::parse(s).unwrap()
    }

    #[test]
    fn dom_sortkey_validation() {
        assert_eq!(SortKey::parse(""), Err(SortKeyError::Empty));
        assert_eq!(SortKey::parse("a0"), Err(SortKeyError::TrailingZero));
        assert_eq!(SortKey::parse("a-b"), Err(SortKeyError::InvalidChar));
        assert_eq!(SortKey::parse(&"a".repeat(MAX_KEY_LEN + 1)), Err(SortKeyError::TooLong));
    }

    #[test]
    fn dom_sortkey_open_bounds() {
        let first = SortKey::first();
        let after = SortKey::between(Some(&first), None).unwrap();
        let before = SortKey::between(None, Some(&first)).unwrap();
        assert!(before < first && first < after);
    }

    #[test]
    fn dom_sortkey_adjacent_keys() {
        let a = k("a");
        let b = k("b");
        let m = SortKey::between(Some(&a), Some(&b)).unwrap();
        assert!(a < m && m < b, "{m:?}");
    }

    #[test]
    fn dom_sortkey_rejects_out_of_order() {
        assert_eq!(SortKey::between(Some(&k("b")), Some(&k("a"))), Err(SortKeyError::OutOfOrder));
        assert_eq!(SortKey::between(Some(&k("a")), Some(&k("a"))), Err(SortKeyError::OutOfOrder));
    }

    #[test]
    fn dom_sortkey_repeated_insert_at_front_stays_valid() {
        let mut upper = SortKey::first();
        for _ in 0..200 {
            let next = SortKey::between(None, Some(&upper)).unwrap();
            assert!(next < upper);
            assert!(SortKey::parse(next.as_str()).is_ok());
            upper = next;
        }
    }

    proptest! {
        #[test]
        fn dom_sortkey_between_is_strictly_between(
            a in "[0-9A-Za-z]{0,6}[1-9A-Za-z]",
            b in "[0-9A-Za-z]{0,6}[1-9A-Za-z]",
        ) {
            let (lo, hi) = (k(&a), k(&b));
            prop_assume!(lo != hi);
            let (lo, hi) = if lo < hi { (lo, hi) } else { (hi, lo) };
            let m = SortKey::between(Some(&lo), Some(&hi)).unwrap();
            prop_assert!(lo < m && m < hi, "lo={:?} m={:?} hi={:?}", lo, m, hi);
            prop_assert!(SortKey::parse(m.as_str()).is_ok());
        }

        #[test]
        fn dom_sortkey_append_sequence_is_sorted(n in 1usize..100) {
            let mut keys = vec![SortKey::first()];
            for _ in 0..n {
                let last = keys.last().cloned();
                keys.push(SortKey::between(last.as_ref(), None).unwrap());
            }
            let mut sorted = keys.clone();
            sorted.sort();
            prop_assert_eq!(keys, sorted);
        }
    }
}
