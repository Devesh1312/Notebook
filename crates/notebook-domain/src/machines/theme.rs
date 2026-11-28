//! Machine #8 — Theme resolution.
//!
//! The user chooses `System | Light | Dark`; the OS reports its appearance
//! (or nothing, if detection fails). The effective theme is derived and an
//! `Apply` effect is emitted only when it actually changes (no flicker).

use super::{StateMachine, Transition};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeState {
    pub mode: ThemeMode,
    /// Last known OS appearance; `None` = detection unavailable.
    pub system: Option<Appearance>,
}

impl ThemeState {
    #[must_use]
    pub fn effective(&self) -> Appearance {
        match self.mode {
            ThemeMode::Light => Appearance::Light,
            ThemeMode::Dark => Appearance::Dark,
            // Graceful fallback when the OS can't tell us.
            ThemeMode::System => self.system.unwrap_or(Appearance::Light),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeEvent {
    SystemChanged(Option<Appearance>),
    UserSelected(ThemeMode),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeEffect {
    Apply(Appearance),
    PersistMode(ThemeMode),
}

pub struct Theme;

impl StateMachine for Theme {
    const NAME: &'static str = "theme";
    type State = ThemeState;
    type Event = ThemeEvent;
    type Effect = ThemeEffect;

    /// Total function: every (state, event) pair is valid.
    fn transition(state: &ThemeState, event: &ThemeEvent) -> Transition<ThemeState, ThemeEffect> {
        let mut next = *state;
        let mut fx = vec![];
        match *event {
            ThemeEvent::SystemChanged(a) => next.system = a,
            ThemeEvent::UserSelected(m) => {
                next.mode = m;
                if m != state.mode {
                    fx.push(ThemeEffect::PersistMode(m));
                }
            }
        }
        if next.effective() != state.effective() {
            fx.insert(0, ThemeEffect::Apply(next.effective()));
        }
        Ok((next, fx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Appearance::{Dark, Light};

    fn st(mode: ThemeMode, system: Option<Appearance>) -> ThemeState {
        ThemeState { mode, system }
    }

    #[test]
    fn sm_theme_follows_system_live() {
        let s = st(ThemeMode::System, Some(Light));
        let (s, fx) = Theme::transition(&s, &ThemeEvent::SystemChanged(Some(Dark))).unwrap();
        assert_eq!(fx, vec![ThemeEffect::Apply(Dark)]);
        assert_eq!(s.effective(), Dark);
    }

    #[test]
    fn sm_theme_forced_mode_ignores_system() {
        let s = st(ThemeMode::Light, Some(Light));
        let (s, fx) = Theme::transition(&s, &ThemeEvent::SystemChanged(Some(Dark))).unwrap();
        assert!(fx.is_empty());
        assert_eq!(s.effective(), Light);
    }

    #[test]
    fn sm_theme_detection_failure_falls_back_to_light() {
        assert_eq!(st(ThemeMode::System, None).effective(), Light);
    }

    #[test]
    fn sm_theme_exhaustive_is_total_and_no_redundant_apply() {
        let modes = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];
        let systems = [None, Some(Light), Some(Dark)];
        for m in modes {
            for sys in systems {
                let s = st(m, sys);
                let events =
                    modes.map(ThemeEvent::UserSelected).into_iter().chain(systems.map(ThemeEvent::SystemChanged));
                for e in events {
                    let (n, fx) = Theme::transition(&s, &e).unwrap();
                    let applied = fx.iter().any(|f| matches!(f, ThemeEffect::Apply(_)));
                    assert_eq!(applied, n.effective() != s.effective(), "{s:?} {e:?}");
                }
            }
        }
    }
}
