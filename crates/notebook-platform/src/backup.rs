//! Backup files: naming, discovery and rotation (the copy itself is done by
//! the storage adapter through SQLite's online-backup API).
//!
//! Layout: `Documents\Notebook\Backups\<Notebook name> (<id8>)\<Name> 2026-11-28 1236.note`

use crate::filename::safe_stem;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Folder holding one notebook's backups.
#[must_use]
pub fn backup_dir(backups_root: &Path, notebook_name: &str, notebook_id: &str) -> PathBuf {
    let short: String = notebook_id.chars().filter(char::is_ascii_alphanumeric).take(8).collect();
    backups_root.join(format!("{} ({short})", safe_stem(notebook_name)))
}

/// Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `"<Name> 2026-11-28 0636.note"` (UTC, sortable).
#[must_use]
pub fn backup_file_name(notebook_name: &str, now_ms: i64) -> String {
    let secs = now_ms.div_euclid(1000);
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let sod = secs.rem_euclid(86_400);
    format!("{} {y:04}-{m:02}-{d:02} {:02}{:02}.note", safe_stem(notebook_name), sod / 3600, (sod % 3600) / 60)
}

/// `.note` files in `dir`, newest first (by modification time).
#[must_use]
pub fn list_backups(dir: &Path) -> Vec<(PathBuf, SystemTime)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<(PathBuf, SystemTime)> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "note"))
        .filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?)))
        .collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.1));
    v
}

/// Milliseconds since the epoch of the newest backup, if any.
#[must_use]
pub fn latest_backup_ms(dir: &Path) -> Option<i64> {
    let (_, t) = list_backups(dir).into_iter().next()?;
    i64::try_from(t.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

/// Delete all but the newest `keep` backups. Returns how many were removed.
pub fn rotate(dir: &Path, keep: usize) -> std::io::Result<usize> {
    let mut removed = 0;
    for (path, _) in list_backups(dir).into_iter().skip(keep) {
        std::fs::remove_file(path)?;
        removed += 1;
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plat_backup_names_are_dated_and_safe() {
        // 2026-11-28 06:36 UTC
        assert_eq!(backup_file_name("My Notebook", 1_795_847_760_000), "My Notebook 2026-11-28 0636.note");
        assert_eq!(backup_file_name("../evil", 0), "_evil 1970-01-01 0000.note");
        let d = backup_dir(Path::new("/b"), "Work", "01a220de-3b45-7564");
        assert_eq!(d, PathBuf::from("/b/Work (01a220de)"));
    }

    #[test]
    fn plat_civil_dates_handle_leap_years() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(11_016), (2000, 2, 29));
        assert_eq!(civil(-1), (1969, 12, 31));
    }

    #[test]
    fn plat_rotation_keeps_newest() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..10 {
            let p = dir.path().join(format!("b{i}.note"));
            std::fs::write(&p, b"x").unwrap();
            let t = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000 + i);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        std::fs::write(dir.path().join("readme.txt"), b"not a backup").unwrap();
        assert_eq!(rotate(dir.path(), 7).unwrap(), 3);
        let left: Vec<_> =
            list_backups(dir.path()).into_iter().map(|(p, _)| p.file_name().unwrap().to_owned()).collect();
        assert_eq!(left.len(), 7);
        assert_eq!(left[0], "b9.note");
        assert!(dir.path().join("readme.txt").exists(), "only .note files are rotated");
        assert_eq!(latest_backup_ms(dir.path()), Some(1_009_000));
    }
}
