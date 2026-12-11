//! `cargo xtask clean` — frees disk space by deleting build output that can be
//! thrown away without slowing the next build.
//!
//! Runs automatically before every `npm run dev` / `npm run build` (and so before
//! every `npx tauri dev|build` and `npm run e2e`) and as the first step of
//! `cargo xtask ci`.
//!
//! What goes, and why it is safe:
//! - `<profile>/incremental` — rustc's incremental caches. They pile up a new
//!   session per build and are the biggest growing folder in `target/`. Cargo
//!   decides what to rebuild from fingerprints, not from these, so unchanged
//!   crates stay fresh; a crate you did change compiles once without them.
//! - `<profile>/bundle` — old MSI/NSIS installers; `tauri build` makes new ones.
//! - `target/doc`, `target/tmp` — `cargo doc` output and test scratch files.
//! - `node_modules/.vite` — Vite/Vitest caches, rebuilt on demand.
//!
//! What stays: compiled crates and fingerprints (`build/`, or `deps/` and
//! `.fingerprint/` in older cargo layouts), so the
//! next build is still incremental. To wipe everything, run `cargo clean`.
//! User data (`*.note`, `*.pre-v*.note` backups) is never touched.
//!
//! Like the CI steps, the list is data: add a folder by adding a row.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Deleted inside every cargo profile folder (target/debug, target/release, target/<triple>/release …).
const PER_PROFILE: &[&str] = &["incremental", "bundle"];
/// Deleted inside the cargo target folder.
const IN_TARGET: &[&str] = &["doc", "tmp"];
/// Deleted inside the repository root.
const IN_ROOT: &[&str] = &["node_modules/.vite"];

#[derive(Debug, Default)]
pub struct Report {
    pub removed: Vec<(PathBuf, u64)>,
    pub failed: Vec<(PathBuf, io::Error)>,
}

impl Report {
    pub fn freed_bytes(&self) -> u64 {
        self.removed.iter().map(|(_, bytes)| bytes).sum()
    }
}

/// The repository root (xtask lives one level below it), whatever the current directory.
pub fn repo_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().unwrap_or(manifest).to_path_buf()
}

/// Cargo's target folder, honouring `CARGO_TARGET_DIR`.
pub fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("target"))
}

/// Existing folders that `clean` would delete. Symlinks/junctions are never followed or deleted.
pub fn candidates(root: &Path, target: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = IN_ROOT.iter().map(|p| root.join(p)).collect();
    // Only touch a folder cargo itself created (it always writes CACHEDIR.TAG), so a
    // mistaken CARGO_TARGET_DIR can never make us delete someone's `doc` or `tmp`.
    if target.join("CACHEDIR.TAG").is_file() {
        out.extend(IN_TARGET.iter().map(|p| target.join(p)));
        for profile in profile_dirs(target) {
            out.extend(PER_PROFILE.iter().map(|p| profile.join(p)));
        }
    }
    out.retain(|p| is_real_dir(p));
    out
}

/// Delete every candidate. Failures (e.g. a file held open by a running app) are
/// reported, never fatal: cleaning must not block a build.
pub fn clean(root: &Path, target: &Path) -> Report {
    let mut report = Report::default();
    for dir in candidates(root, target) {
        let bytes = size_of(&dir);
        match fs::remove_dir_all(&dir) {
            Ok(()) => report.removed.push((dir, bytes)),
            Err(e) => report.failed.push((dir, e)),
        }
    }
    report
}

/// Profile folders: `target/<profile>` or, when building for an explicit target
/// triple, `target/<triple>/<profile>`. Cargo marks each with a `.cargo-lock`
/// file; older layouts also have a `.fingerprint` folder.
fn profile_dirs(target: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for dir in subdirs(target) {
        if is_profile(&dir) {
            found.push(dir);
        } else {
            found.extend(subdirs(&dir).into_iter().filter(|d| is_profile(d)));
        }
    }
    found
}

fn is_profile(dir: &Path) -> bool {
    dir.join(".cargo-lock").symlink_metadata().is_ok_and(|m| m.is_file()) || is_real_dir(&dir.join(".fingerprint"))
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// A directory that is not a symlink or junction.
fn is_real_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_dir())
}

fn size_of(path: &Path) -> u64 {
    let Ok(meta) = path.symlink_metadata() else { return 0 };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(path) else { return 0 };
    entries.flatten().map(|e| size_of(&e.path())).sum()
}

pub fn human(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = "B";
    for u in UNITS {
        unit = u;
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
    }
    if unit == "B" {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {unit}")
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn file(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![0u8; bytes]).unwrap();
    }

    /// A target folder shaped like cargo's, with things to delete and things to keep.
    fn fake_repo() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let target = root.join("target");
        file(&target.join("CACHEDIR.TAG"), 10);
        // debug: current cargo layout (.cargo-lock + build/<crate>/<hash>/…).
        let debug = target.join("debug");
        file(&debug.join(".cargo-lock"), 0);
        file(&debug.join("build/foo/0123abcd/fingerprint/lib-foo"), 1);
        file(&debug.join("build/foo/0123abcd/out/libfoo.rlib"), 100);
        file(&debug.join("incremental/foo-1/s-1/dep-graph.bin"), 1000);
        // release + cross-target: older layout (.fingerprint/ + deps/).
        for profile in ["release", "x86_64-pc-windows-msvc/release"] {
            let p = target.join(profile);
            file(&p.join(".fingerprint/a/hash"), 1);
            file(&p.join("deps/libfoo.rlib"), 100);
            file(&p.join("build/foo/out"), 5);
            file(&p.join("incremental/foo-1/s-1/dep-graph.bin"), 1000);
        }
        file(&target.join("release/bundle/msi/Notebook.msi"), 500);
        file(&target.join("release/notebook.exe"), 50);
        file(&target.join("doc/index.html"), 20);
        file(&root.join("node_modules/.vite/deps/x.js"), 30);
        file(&root.join("node_modules/react/index.js"), 3);
        file(&root.join("Documents/My Notebook.note"), 7);
        file(&root.join("Documents/Backups/My Notebook.pre-v2.note"), 7);
        file(&root.join("ui/dist/index.html"), 4);
        (tmp, root, target)
    }

    #[test]
    fn clean_removes_disposable_output_and_reports_bytes() {
        let (_tmp, root, target) = fake_repo();
        let report = clean(&root, &target);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        // 3 × incremental (1000) + bundle (500) + doc (20) + vite cache (30)
        assert_eq!(report.freed_bytes(), 3 * 1000 + 500 + 20 + 30);
        for gone in [
            "target/debug/incremental",
            "target/release/incremental",
            "target/x86_64-pc-windows-msvc/release/incremental",
            "target/release/bundle",
            "target/doc",
            "node_modules/.vite",
        ] {
            assert!(!root.join(gone).exists(), "{gone} should be deleted");
        }
    }

    #[test]
    fn clean_keeps_build_cache_binaries_and_user_data() {
        let (_tmp, root, target) = fake_repo();
        clean(&root, &target);
        for kept in [
            "target/CACHEDIR.TAG",
            "target/debug/.cargo-lock",
            "target/debug/build/foo/0123abcd/out/libfoo.rlib",
            "target/debug/build/foo/0123abcd/fingerprint/lib-foo",
            "target/release/deps/libfoo.rlib",
            "target/release/.fingerprint/a/hash",
            "target/release/build/foo/out",
            "target/release/notebook.exe",
            "node_modules/react/index.js",
            "Documents/My Notebook.note",
            "Documents/Backups/My Notebook.pre-v2.note",
            "ui/dist/index.html",
        ] {
            assert!(root.join(kept).exists(), "{kept} must be kept");
        }
    }

    #[test]
    fn clean_is_idempotent() {
        let (_tmp, root, target) = fake_repo();
        clean(&root, &target);
        let again = clean(&root, &target);
        assert!(again.removed.is_empty() && again.failed.is_empty());
    }

    #[test]
    fn folder_without_cargo_tag_is_never_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let not_cargo = tmp.path().join("somewhere");
        file(&not_cargo.join("doc/thesis.docx"), 9);
        file(&not_cargo.join("tmp/keep.txt"), 9);
        file(&not_cargo.join("debug/.fingerprint/x"), 1);
        file(&not_cargo.join("debug/incremental/x"), 1);
        let report = clean(tmp.path(), &not_cargo);
        assert!(report.removed.is_empty());
        assert!(not_cargo.join("doc/thesis.docx").exists());
        assert!(not_cargo.join("debug/incremental/x").exists());
    }

    #[test]
    fn missing_target_is_fine() {
        let tmp = tempfile::tempdir().unwrap();
        let report = clean(tmp.path(), &tmp.path().join("target"));
        assert!(report.removed.is_empty() && report.failed.is_empty());
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human(0), "0 B");
        assert_eq!(human(1023), "1023 B");
        assert_eq!(human(1536), "1.5 KB");
        assert_eq!(human(3 * 1024 * 1024 * 1024), "3.0 GB");
    }
}
