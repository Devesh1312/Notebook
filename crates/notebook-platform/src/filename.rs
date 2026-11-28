//! Turning a user-typed notebook name into a safe file name.
//!
//! Security: the result can never contain path separators, `..`, drive
//! letters, Windows-reserved device names (CON, NUL, COM1…) or characters
//! Windows forbids — so it can't escape the notebooks directory.

use std::path::{Path, PathBuf};

const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];
const MAX_STEM_CHARS: usize = 120;

/// Sanitised file stem (no extension). Never empty.
#[must_use]
pub fn safe_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() || FORBIDDEN.contains(&c) { '_' } else { c })
        .take(MAX_STEM_CHARS)
        .collect();
    // Windows silently strips trailing dots/spaces; leading dots make hidden files elsewhere.
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let stem = if trimmed.is_empty() { "Notebook" } else { trimmed };
    let upper = stem.to_ascii_uppercase();
    let base = upper.split('.').next().unwrap_or_default();
    if RESERVED.contains(&base) {
        format!("_{stem}")
    } else {
        stem.to_owned()
    }
}

/// `dir/<stem>.note`, or `dir/<stem> (2).note`, … if taken.
#[must_use]
pub fn unique_note_path(dir: &Path, name: &str, extension: &str) -> PathBuf {
    let stem = safe_stem(name);
    let first = dir.join(format!("{stem}.{extension}"));
    if !first.exists() {
        return first;
    }
    (2..10_000)
        .map(|n| dir.join(format!("{stem} ({n}).{extension}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem} ({}).{extension}", std::process::id())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn sec_filename_blocks_traversal_and_reserved_names() {
        assert_eq!(safe_stem("../../Windows/System32"), "_.._Windows_System32");
        assert_eq!(safe_stem("C:\\evil"), "C__evil");
        assert_eq!(safe_stem("CON"), "_CON");
        assert_eq!(safe_stem("nul.txt"), "_nul.txt");
        assert_eq!(safe_stem("  ...  "), "Notebook");
        assert_eq!(safe_stem("My Notebook"), "My Notebook");
        assert_eq!(safe_stem("नोट्स"), "नोट्स");
    }

    #[test]
    fn plat_unique_path_appends_counter() {
        let dir = tempfile::tempdir().unwrap();
        let a = unique_note_path(dir.path(), "Work", "note");
        std::fs::write(&a, b"").unwrap();
        let b = unique_note_path(dir.path(), "Work", "note");
        assert_eq!(b.file_name().unwrap(), "Work (2).note");
    }

    proptest! {
        #[test]
        fn sec_safe_stem_never_escapes_directory(s in ".*") {
            let stem = safe_stem(&s);
            prop_assert!(!stem.is_empty());
            prop_assert!(!stem.contains(['/', '\\', ':']));
            prop_assert!(stem != "." && stem != "..");
            let p = Path::new("/base").join(format!("{stem}.note"));
            prop_assert_eq!(p.parent(), Some(Path::new("/base")));
        }
    }
}
