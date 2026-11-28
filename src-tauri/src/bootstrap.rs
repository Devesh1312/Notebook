//! Startup and shutdown, driven by the app-lifecycle state machine (#1).

use crate::actor::lock;
use crate::notebooks::{self, handle_external, note_args};
use crate::state::AppState;
use crate::theme;
use notebook_app::TracedMachine;
use notebook_domain::machines::lifecycle::{LifecycleEffect, LifecycleEvent, LifecycleState};
use notebook_domain::machines::theme::{Theme, ThemeState};
use notebook_platform::{LoadOutcome, Settings};
use std::collections::VecDeque;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_window_state::{AppHandleExt, StateFlags};
use tracing::{error, info, warn};

const FLUSH_TIMEOUT: Duration = Duration::from_secs(5);
const UI_FLUSH_TIMEOUT: Duration = Duration::from_secs(3);
pub const FLUSH_EVENT: &str = "flush-requested";
/// If the UI never signals readiness (e.g. a JS crash), show the window anyway.
const SHOW_WINDOW_FALLBACK: Duration = Duration::from_secs(4);

fn fire(app: &AppHandle, e: LifecycleEvent) -> Vec<LifecycleEffect> {
    lock(&app.state::<AppState>().lifecycle).fire(e).unwrap_or_default()
}

/// Run effects, feeding resulting events back in, until quiescent.
/// Returns `false` if the machine rejected `first` (nothing happened).
fn run(app: &AppHandle, first: LifecycleEvent) -> bool {
    let accepted = lock(&app.state::<AppState>().lifecycle).fire(first);
    let Ok(effects) = accepted else { return false };
    let mut queue: VecDeque<LifecycleEffect> = effects.into();
    while let Some(fx) = queue.pop_front() {
        if let Some(next) = execute(app, fx) {
            queue.extend(fire(app, next));
        }
    }
    true
}

fn execute(app: &AppHandle, fx: LifecycleEffect) -> Option<LifecycleEvent> {
    let state = app.state::<AppState>();
    match fx {
        LifecycleEffect::LoadSettings => match state.settings_store.load() {
            LoadOutcome::Loaded(s) => {
                *lock(&state.settings) = s;
                Some(LifecycleEvent::SettingsLoaded)
            }
            LoadOutcome::Missing => {
                info!("first run: using default settings");
                Some(LifecycleEvent::SettingsLoaded)
            }
            LoadOutcome::Corrupt { backup } => {
                warn!(backup = ?backup, "settings were corrupt");
                Some(LifecycleEvent::SettingsCorrupt)
            }
        },
        // `SettingsStore::load` already moved the bad file aside.
        LifecycleEffect::BackupCorruptSettings => None,
        LifecycleEffect::UseDefaultSettings => {
            *lock(&state.settings) = Settings::default();
            state.save_settings();
            Some(LifecycleEvent::RecoveryDone)
        }
        LifecycleEffect::RestoreSession => {
            init_theme(app);
            restore_session(app);
            Some(LifecycleEvent::SessionRestored)
        }
        // The UI calls `ui_ready` once it has painted with the right theme.
        LifecycleEffect::ShowMainWindow => None,
        LifecycleEffect::FlushAll => {
            let app = app.clone();
            // Off the UI thread: flushing may take a moment.
            std::thread::spawn(move || {
                let state = app.state::<AppState>();
                // 1. Ask the UI to save edits still in its debounce window; wait briefly.
                let (tx, rx) = std::sync::mpsc::channel();
                *lock(&state.flush_ack) = Some(tx);
                if app.emit(FLUSH_EVENT, ()).is_ok() && rx.recv_timeout(UI_FLUSH_TIMEOUT).is_err() {
                    warn!("UI did not confirm flush in time");
                }
                // 2. Persist window + settings, 3. close every notebook.
                if state.isolated {
                    // window-state plugin not loaded in isolated runs
                } else if let Err(e) = app.save_window_state(StateFlags::all()) {
                    warn!(error = %e, "could not save window state");
                }
                state.save_settings();
                let ok = state.take_all_notebooks().iter().all(|nb| nb.shutdown(FLUSH_TIMEOUT));
                run(&app, if ok { LifecycleEvent::FlushCompleted } else { LifecycleEvent::FlushTimedOut });
            });
            None
        }
        LifecycleEffect::LogFlushTimeout => {
            error!("shutdown flush timed out; exiting anyway");
            None
        }
        LifecycleEffect::Exit => {
            app.exit(0);
            None
        }
    }
}

fn init_theme(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mode = lock(&state.settings).theme;
    let system = theme::detect_system(app);
    *lock(&state.theme) = TracedMachine::<Theme>::new(ThemeState { mode, system }, "main");
    info!(?mode, ?system, "theme initialised");
    theme::set_mode(app, mode);
}

/// Reopen every notebook that was open last time; on first run create
/// `Documents\Notebook\My Notebook.note`. Failures become UI notices.
fn restore_session(app: &AppHandle) {
    let state = app.state::<AppState>();
    let pruned = crate::journal::prune(&state.paths.recovery, Duration::from_secs(30 * 86_400));
    if pruned > 0 {
        info!(pruned, "old crash-journal entries removed");
    }
    let (paths, first_run) = {
        let s = lock(&state.settings);
        (s.open_notebooks.clone(), s.open_notebooks.is_empty() && s.recent.is_empty())
    };
    for p in &paths {
        if let Err(e) = notebooks::open_path(app, p) {
            error!(code = e.code, path = %p.display(), "could not reopen notebook");
            lock(&state.settings).forget_open(p);
            state.push_notice(e);
        }
    }
    if first_run {
        if let Err(e) = notebooks::open_or_create_default(app) {
            state.push_notice(e);
        }
    }
    let last = lock(&state.settings).last_notebook.clone();
    *lock(&state.focus_request) = last.and_then(|p| state.find_by_path(&p)).map(|a| a.id());
    state.save_settings();
    // Opened by double-clicking a .note file?
    let args: Vec<String> = std::env::args().collect();
    for p in note_args(&args) {
        handle_external(app, p);
    }
}

pub fn start(app: &AppHandle) {
    run(app, LifecycleEvent::Boot);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SHOW_WINDOW_FALLBACK);
        if let Some(w) = app.get_webview_window("main") {
            if !w.is_visible().unwrap_or(true) {
                warn!("UI did not report ready; showing window anyway");
                let _ = w.show();
            }
        }
    });
}

/// Returns `true` if the close must be deferred (we flush first, then exit).
pub fn on_close_requested(app: &AppHandle) -> bool {
    let current = *lock(&app.state::<AppState>().lifecycle).state();
    if current == LifecycleState::Exited {
        return false;
    }
    // If shutdown can't start (e.g. still booting), let the window close normally
    // instead of trapping the user with a window that ignores the close button.
    run(app, LifecycleEvent::ShutdownRequested)
}
