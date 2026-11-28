//! Validated display name for notebooks, sections and pages.

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MAX_NAME_CHARS: usize = 255;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum NameError {
    #[error("name must not be empty")]
    Empty,
    #[error("name must be at most {MAX_NAME_CHARS} characters")]
    TooLong,
    #[error("name must not contain control characters")]
    ControlChar,
}

/// A trimmed, non-empty, bounded name without control characters.
/// Constructing one is the only way to get one — invalid names are unrepresentable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Name(String);

impl Name {
    pub fn parse(raw: &str) -> Result<Self, NameError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(NameError::Empty);
        }
        if trimmed.chars().count() > MAX_NAME_CHARS {
            return Err(NameError::TooLong);
        }
        // Rejects C0/C1 controls and bidi overrides (spoofing vector, e.g. U+202E).
        if trimmed.chars().any(|c| c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')) {
            return Err(NameError::ControlChar);
        }
        Ok(Self(trimmed.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Name {
    type Error = NameError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Name> for String {
    fn from(n: Name) -> Self {
        n.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn dom_name_trims() {
        assert_eq!(Name::parse("  Work  ").unwrap().as_str(), "Work");
    }

    #[test]
    fn dom_name_rejects_empty_and_whitespace() {
        assert_eq!(Name::parse(""), Err(NameError::Empty));
        assert_eq!(Name::parse(" \t "), Err(NameError::Empty));
    }

    #[test]
    fn dom_name_length_counts_chars_not_bytes() {
        let ok = "é".repeat(MAX_NAME_CHARS);
        assert!(Name::parse(&ok).is_ok());
        assert_eq!(Name::parse(&"a".repeat(MAX_NAME_CHARS + 1)), Err(NameError::TooLong));
    }

    #[test]
    fn dom_name_rejects_control_and_bidi_chars() {
        assert_eq!(Name::parse("a\u{0}b"), Err(NameError::ControlChar));
        assert_eq!(Name::parse("a\nb"), Err(NameError::ControlChar));
        assert_eq!(Name::parse("evil\u{202E}txt.exe"), Err(NameError::ControlChar));
    }

    #[test]
    fn dom_name_try_from_validates() {
        // serde deserialization goes through TryFrom<String>.
        assert_eq!(Name::try_from(String::new()), Err(NameError::Empty));
        assert!(Name::try_from("ok".to_owned()).is_ok());
    }

    proptest! {
        #[test]
        fn dom_name_parse_never_panics(s in ".*") {
            let _ = Name::parse(&s);
        }

        #[test]
        fn dom_name_parse_is_idempotent(s in "[a-zA-Z0-9 ]{1,40}") {
            if let Ok(n) = Name::parse(&s) {
                prop_assert_eq!(Name::parse(n.as_str()).unwrap(), n);
            }
        }
    }
}
