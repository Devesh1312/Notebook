//! `cargo xtask ci` — the regression gate. Every step must pass before a feature lands.
//! Steps are data (open/closed): add a step by adding a row, not by editing control flow.
//!
//! `cargo xtask clean` — frees disk space before a build (see `clean.rs`).

mod clean;

use std::process::{Command, ExitCode};
use std::time::Instant;

struct Step {
    name: &'static str,
    program: &'static str,
    args: &'static [&'static str],
    /// Optional tools (e.g. cargo-audit) are skipped with a warning when not installed.
    optional: bool,
}

/// `npm` is a .cmd shim on Windows.
const NPM: &str = if cfg!(windows) { "npm.cmd" } else { "npm" };

const CI: &[Step] = &[
    Step { name: "format", program: "cargo", args: &["fmt", "--all", "--", "--check"], optional: false },
    Step {
        name: "clippy",
        program: "cargo",
        args: &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"],
        optional: false,
    },
    Step { name: "tests", program: "cargo", args: &["test", "--workspace", "--quiet"], optional: false },
    Step { name: "ui-types", program: NPM, args: &["run", "--silent", "typecheck"], optional: false },
    Step { name: "ui-tests", program: NPM, args: &["test", "--silent"], optional: false },
    Step { name: "audit", program: "cargo", args: &["audit"], optional: true },
    Step { name: "npm-audit", program: NPM, args: &["audit", "--omit=dev", "--audit-level=high"], optional: false },
    Step { name: "deny", program: "cargo", args: &["deny", "check"], optional: true },
    Step { name: "e2e-types", program: NPM, args: &["exec", "--", "tsc", "--noEmit", "-p", "e2e"], optional: false },
    // Builds the app and drives it through tauri-driver + Edge WebDriver (isolated data dir).
    Step { name: "e2e", program: NPM, args: &["run", "--silent", "e2e"], optional: true },
];

fn tool_installed(step: &Step) -> bool {
    match step.args.first() {
        Some(sub) if step.program == "cargo" && matches!(*sub, "audit" | "deny") => {
            Command::new("cargo").args([sub, "--version"]).output().is_ok_and(|o| o.status.success())
        }
        Some(&"run") if step.name == "e2e" => e2e_drivers_present(),
        _ => true,
    }
}

/// tauri-driver (cargo install tauri-driver) and a WebView2-matching msedgedriver in .tools/.
fn e2e_drivers_present() -> bool {
    let exe = if cfg!(windows) { ".exe" } else { "" };
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(std::path::PathBuf::from);
    let tauri_driver = std::env::var_os("TAURI_DRIVER")
        .map(std::path::PathBuf::from)
        .or_else(|| home.map(|h| h.join(".cargo").join("bin").join(format!("tauri-driver{exe}"))));
    let edge = std::env::var_os("MSEDGEDRIVER")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::Path::new(".tools").join("msedgedriver").join(format!("msedgedriver{exe}")));
    tauri_driver.is_some_and(|p| p.is_file()) && edge.is_file()
}

/// Free disk space. Never fails the caller: a locked file is a warning, not an error.
fn run_clean() {
    let root = clean::repo_root();
    let report = clean::clean(&root, &clean::target_dir(&root));
    for (dir, bytes) in &report.removed {
        let shown = dir.strip_prefix(&root).unwrap_or(dir);
        eprintln!("   removed  {} ({})", shown.display(), clean::human(*bytes));
    }
    for (dir, err) in &report.failed {
        eprintln!("⚠  could not remove {}: {err}", dir.display());
    }
    eprintln!("✔  {:<8} freed {}", "clean", clean::human(report.freed_bytes()));
}

fn run(steps: &[Step]) -> ExitCode {
    let started = Instant::now();
    run_clean();
    for step in steps {
        if step.optional && !tool_installed(step) {
            eprintln!("⚠  {:<8} skipped (tool not installed: cargo install cargo-{})", step.name, step.name);
            continue;
        }
        eprintln!("▶  {:<8} {} {}", step.name, step.program, step.args.join(" "));
        let t = Instant::now();
        match Command::new(step.program).args(step.args).status() {
            Ok(s) if s.success() => eprintln!("✔  {:<8} {:.1}s", step.name, t.elapsed().as_secs_f32()),
            Ok(s) => {
                eprintln!("✘  {:<8} failed ({s})", step.name);
                return ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!("✘  {:<8} could not start: {e}", step.name);
                return ExitCode::FAILURE;
            }
        }
    }
    eprintln!("✔  CI gate passed in {:.1}s", started.elapsed().as_secs_f32());
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("ci") => run(CI),
        Some("clean") => {
            run_clean();
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: cargo xtask ci | cargo xtask clean");
            ExitCode::FAILURE
        }
    }
}
