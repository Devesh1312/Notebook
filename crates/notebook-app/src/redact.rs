//! Privacy: note content must never reach log files. Log *this* instead.

use std::fmt;

/// Displays as `<redacted len=N>`; never shows the content itself.
pub struct Redacted<'a>(pub &'a str);

impl fmt::Display for Redacted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<redacted len={}>", self.0.chars().count())
    }
}

impl fmt::Debug for Redacted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sec_redacted_never_prints_content() {
        let s = format!("{} {:?}", Redacted("my secret diary"), Redacted("pw"));
        assert!(!s.contains("secret") && !s.contains("pw"));
        assert_eq!(s, "<redacted len=15> <redacted len=2>");
    }
}
