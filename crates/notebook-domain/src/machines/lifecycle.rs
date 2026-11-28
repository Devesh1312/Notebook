//! Machine #1 — Application lifecycle.
//!
//! ```text
//! Starting ─Boot─▶ LoadingSettings ─Loaded─▶ RestoringSession ─Restored─▶ Ready
//!                       └─Corrupt─▶ Recovery ─RecoveryDone─▶ RestoringSession
//! (LoadingSettings | Recovery | RestoringSession | Ready) ─ShutdownRequested─▶ ShuttingDown
//! ShuttingDown ─FlushCompleted | FlushTimedOut─▶ Exited
//! ```

use super::{StateMachine, Transition};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleState {
    Starting,
    LoadingSettings,
    Recovery,
    RestoringSession,
    Ready,
    ShuttingDown,
    Exited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleEvent {
    Boot,
    SettingsLoaded,
    SettingsCorrupt,
    RecoveryDone,
    SessionRestored,
    ShutdownRequested,
    FlushCompleted,
    FlushTimedOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleEffect {
    LoadSettings,
    BackupCorruptSettings,
    UseDefaultSettings,
    RestoreSession,
    ShowMainWindow,
    /// Flush every open session; the runner arms a timeout (5 s).
    FlushAll,
    LogFlushTimeout,
    Exit,
}

pub struct AppLifecycle;

impl StateMachine for AppLifecycle {
    const NAME: &'static str = "app-lifecycle";
    type State = LifecycleState;
    type Event = LifecycleEvent;
    type Effect = LifecycleEffect;

    fn transition(state: &LifecycleState, event: &LifecycleEvent) -> Transition<LifecycleState, LifecycleEffect> {
        use LifecycleEffect as F;
        use LifecycleEvent as E;
        use LifecycleState as S;

        Ok(match (state, event) {
            (S::Starting, E::Boot) => (S::LoadingSettings, vec![F::LoadSettings]),
            (S::LoadingSettings, E::SettingsLoaded) => (S::RestoringSession, vec![F::RestoreSession]),
            (S::LoadingSettings, E::SettingsCorrupt) => {
                (S::Recovery, vec![F::BackupCorruptSettings, F::UseDefaultSettings])
            }
            (S::Recovery, E::RecoveryDone) => (S::RestoringSession, vec![F::RestoreSession]),
            (S::RestoringSession, E::SessionRestored) => (S::Ready, vec![F::ShowMainWindow]),

            (S::LoadingSettings | S::Recovery | S::RestoringSession | S::Ready, E::ShutdownRequested) => {
                (S::ShuttingDown, vec![F::FlushAll])
            }
            // Close clicked repeatedly while flushing: ignore.
            (S::ShuttingDown, E::ShutdownRequested) => (S::ShuttingDown, vec![]),
            (S::ShuttingDown, E::FlushCompleted) => (S::Exited, vec![F::Exit]),
            (S::ShuttingDown, E::FlushTimedOut) => (S::Exited, vec![F::LogFlushTimeout, F::Exit]),

            _ => return Self::reject(state, event),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use LifecycleEvent as E;
    use LifecycleState as S;

    const STATES: [S; 7] =
        [S::Starting, S::LoadingSettings, S::Recovery, S::RestoringSession, S::Ready, S::ShuttingDown, S::Exited];
    const EVENTS: [E; 8] = [
        E::Boot,
        E::SettingsLoaded,
        E::SettingsCorrupt,
        E::RecoveryDone,
        E::SessionRestored,
        E::ShutdownRequested,
        E::FlushCompleted,
        E::FlushTimedOut,
    ];

    /// SM-LIFECYCLE-01: exact transition table; any change to it must update this test.
    #[test]
    fn sm_lifecycle_exhaustive_table() {
        let expected_ok: &[(S, E, S)] = &[
            (S::Starting, E::Boot, S::LoadingSettings),
            (S::LoadingSettings, E::SettingsLoaded, S::RestoringSession),
            (S::LoadingSettings, E::SettingsCorrupt, S::Recovery),
            (S::LoadingSettings, E::ShutdownRequested, S::ShuttingDown),
            (S::Recovery, E::RecoveryDone, S::RestoringSession),
            (S::Recovery, E::ShutdownRequested, S::ShuttingDown),
            (S::RestoringSession, E::SessionRestored, S::Ready),
            (S::RestoringSession, E::ShutdownRequested, S::ShuttingDown),
            (S::Ready, E::ShutdownRequested, S::ShuttingDown),
            (S::ShuttingDown, E::ShutdownRequested, S::ShuttingDown),
            (S::ShuttingDown, E::FlushCompleted, S::Exited),
            (S::ShuttingDown, E::FlushTimedOut, S::Exited),
        ];
        for s in STATES {
            for e in EVENTS {
                let got = AppLifecycle::transition(&s, &e).map(|(n, _)| n).ok();
                let want = expected_ok.iter().find(|(a, b, _)| *a == s && *b == e).map(|(_, _, n)| *n);
                assert_eq!(got, want, "({s:?}, {e:?})");
            }
        }
    }

    #[test]
    fn sm_lifecycle_corrupt_settings_are_backed_up_not_lost() {
        let (_, fx) = AppLifecycle::transition(&S::LoadingSettings, &E::SettingsCorrupt).unwrap();
        assert_eq!(fx, vec![LifecycleEffect::BackupCorruptSettings, LifecycleEffect::UseDefaultSettings]);
    }

    #[test]
    fn sm_lifecycle_flush_timeout_still_exits() {
        let (s, fx) = AppLifecycle::transition(&S::ShuttingDown, &E::FlushTimedOut).unwrap();
        assert_eq!(s, S::Exited);
        assert!(fx.contains(&LifecycleEffect::Exit));
    }
}
