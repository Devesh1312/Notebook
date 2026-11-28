//! Theme controller: executes effects of the theme state machine (#8).
//!
//! * `System` mode → native window theme follows the OS (`set_theme(None)`),
//!   OS changes arrive as `WindowEvent::ThemeChanged`.
//! * Forced modes → `set_theme(Some(..))`; OS events are ignored meanwhile
//!   (while forced, the window reports the forced theme, not the OS one).

use crate::actor::lock;
use crate::dto::ThemeDto;
use crate::state::AppState;
use notebook_domain::machines::theme::{Appearance, ThemeEffect, ThemeEvent, ThemeMode};
use tauri::{AppHandle, Emitter, Manager};
use tracing::{debug, warn};

pub const THEME_EVENT: &str = "theme-changed";

fn to_appearance(t: tauri::Theme) -> Option<Appearance> {
    match t {
        tauri::Theme::Light => Some(Appearance::Light),
        tauri::Theme::Dark => Some(Appearance::Dark),
        _ => None,
    }
}

/// Feed an event to the machine and run its effects.
pub fn dispatch(app: &AppHandle, event: ThemeEvent) -> ThemeDto {
    let state = app.state::<AppState>();
    let (effects, dto) = {
        let mut m = lock(&state.theme);
        let effects = m.fire(event).unwrap_or_default();
        (effects, ThemeDto::from(m.state()))
    };
    for fx in effects {
        match fx {
            ThemeEffect::Apply(a) => debug!(appearance = ?a, "applying theme"),
            ThemeEffect::PersistMode(mode) => {
                lock(&state.settings).theme = mode;
                state.save_settings();
            }
        }
    }
    sync_window(app, dto.mode);
    if let Err(e) = app.emit(THEME_EVENT, &dto) {
        warn!(error = %e, "could not emit theme event");
    }
    dto
}

/// Make the native window chrome match the chosen mode.
fn sync_window(app: &AppHandle, mode: ThemeMode) {
    let Some(w) = app.get_webview_window("main") else { return };
    let forced = match mode {
        ThemeMode::System => None,
        ThemeMode::Light => Some(tauri::Theme::Light),
        ThemeMode::Dark => Some(tauri::Theme::Dark),
    };
    if let Err(e) = w.set_theme(forced) {
        warn!(error = %e, "could not set window theme");
    }
}

/// Read the real OS appearance (window must not be forced at that moment).
pub fn detect_system(app: &AppHandle) -> Option<Appearance> {
    let w = app.get_webview_window("main")?;
    w.theme().ok().and_then(to_appearance)
}

/// User picked System/Light/Dark.
pub fn set_mode(app: &AppHandle, mode: ThemeMode) -> ThemeDto {
    let dto = dispatch(app, ThemeEvent::UserSelected(mode));
    if mode == ThemeMode::System {
        // Window is unforced now, so this reports the OS value.
        return dispatch(app, ThemeEvent::SystemChanged(detect_system(app)));
    }
    dto
}

/// OS theme changed (Settings → Personalization → Colors).
pub fn on_system_theme_changed(app: &AppHandle, t: tauri::Theme) {
    let state = app.state::<AppState>();
    let mode = lock(&state.theme).state().mode;
    if mode == ThemeMode::System {
        dispatch(app, ThemeEvent::SystemChanged(to_appearance(t)));
    }
}
