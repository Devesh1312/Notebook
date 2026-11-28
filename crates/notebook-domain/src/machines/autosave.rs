//! Machine #3 — Page autosave (one per open page).
//!
//! ```text
//!  Clean ─Edited─▶ Dirty ─Tick(idle ≥ debounce ∨ age ≥ max_wait) / Flush─▶ Saving ─Ok─▶ Clean
//!                    ▲                                                   │  └─Ok (edited while saving)─▶ Dirty
//!                    │                                                   ├─Err(n < max)─▶ RetryWait ─Tick(due)/Flush─▶ Saving
//!                    │                                                   ├─Err(n = max)─▶ GaveUp ─Flush(user retry)─▶ Saving
//!                    └────────────────ConflictResolved────── Conflict ◀──┘ (stale rev)
//! ```
//!
//! Invariant (tested with proptest): an edit is never "forgotten" — the
//! machine only reaches `Clean` via a successful save that started after the
//! last edit.

use super::{StateMachine, Transition};
use crate::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutosavePolicy {
    /// Save after this much idle time since the last keystroke.
    pub debounce_ms: i64,
    /// …but never let unsaved edits get older than this while typing continuously.
    pub max_wait_ms: i64,
    pub max_attempts: u32,
    pub backoff_base_ms: i64,
}

impl Default for AutosavePolicy {
    fn default() -> Self {
        Self { debounce_ms: 600, max_wait_ms: 5_000, max_attempts: 5, backoff_base_ms: 500 }
    }
}

impl AutosavePolicy {
    /// Exponential backoff: base·2^(attempt-1), capped at 30 s.
    #[must_use]
    pub fn backoff_ms(&self, attempt: u32) -> i64 {
        let exp = attempt.saturating_sub(1).min(16);
        self.backoff_base_ms.saturating_mul(1_i64 << exp).min(30_000)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutosaveState {
    Clean,
    Dirty {
        first_edit: Timestamp,
        last_edit: Timestamp,
    },
    Saving {
        attempt: u32,
        edited_during: bool,
    },
    RetryWait {
        attempt: u32,
        retry_at: Timestamp,
    },
    /// Retries exhausted: a persistent "Not saved" banner is shown; edits stay in memory + crash journal.
    GaveUp {
        attempt: u32,
    },
    /// The stored revision moved under us (e.g. same page edited in two windows).
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutosaveEvent {
    Edited {
        now: Timestamp,
    },
    Tick {
        now: Timestamp,
    },
    /// Save immediately (page switch, window blur, app shutdown, user "retry").
    Flush,
    SaveSucceeded {
        now: Timestamp,
    },
    SaveFailed {
        now: Timestamp,
    },
    ConflictDetected,
    ConflictResolved {
        now: Timestamp,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutosaveEffect {
    StartSave,
    WriteCrashJournal,
    ClearCrashJournal,
    ShowStatus(SaveStatus),
}

/// What the status-bar indicator shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveStatus {
    Saved,
    Saving,
    Retrying,
    NotSaved,
    Conflict,
}

pub struct Autosave;

impl Autosave {
    /// Variant of `transition` with an explicit policy (the trait uses the default).
    pub fn transition_with(
        p: &AutosavePolicy,
        state: &AutosaveState,
        event: &AutosaveEvent,
    ) -> Transition<AutosaveState, AutosaveEffect> {
        use AutosaveEffect as F;
        use AutosaveEvent as E;
        use AutosaveState as S;

        let start = |attempt| {
            (S::Saving { attempt, edited_during: false }, vec![F::StartSave, F::ShowStatus(SaveStatus::Saving)])
        };

        Ok(match (state, event) {
            // ── Clean ──
            (S::Clean, E::Edited { now }) => (S::Dirty { first_edit: *now, last_edit: *now }, vec![]),
            (S::Clean, E::Tick { .. } | E::Flush) => (S::Clean, vec![]),

            // ── Dirty (debouncing) ──
            (S::Dirty { first_edit, .. }, E::Edited { now }) => {
                (S::Dirty { first_edit: *first_edit, last_edit: *now }, vec![])
            }
            (S::Dirty { first_edit, last_edit }, E::Tick { now }) => {
                let idle = now.millis_since(*last_edit) >= p.debounce_ms;
                let too_old = now.millis_since(*first_edit) >= p.max_wait_ms;
                if idle || too_old {
                    start(1)
                } else {
                    (state.clone(), vec![])
                }
            }
            (S::Dirty { .. }, E::Flush) => start(1),

            // ── Saving ──
            (S::Saving { attempt, .. }, E::Edited { .. }) => {
                (S::Saving { attempt: *attempt, edited_during: true }, vec![])
            }
            (S::Saving { .. }, E::Tick { .. } | E::Flush) => (state.clone(), vec![]),
            (S::Saving { edited_during: false, .. }, E::SaveSucceeded { .. }) => {
                (S::Clean, vec![F::ClearCrashJournal, F::ShowStatus(SaveStatus::Saved)])
            }
            (S::Saving { edited_during: true, .. }, E::SaveSucceeded { now }) => {
                (S::Dirty { first_edit: *now, last_edit: *now }, vec![])
            }
            (S::Saving { attempt, .. }, E::SaveFailed { now }) => {
                if *attempt >= p.max_attempts {
                    (S::GaveUp { attempt: *attempt }, vec![F::WriteCrashJournal, F::ShowStatus(SaveStatus::NotSaved)])
                } else {
                    (
                        S::RetryWait { attempt: *attempt, retry_at: now.plus_millis(p.backoff_ms(*attempt)) },
                        vec![F::WriteCrashJournal, F::ShowStatus(SaveStatus::Retrying)],
                    )
                }
            }
            (S::Saving { .. }, E::ConflictDetected) => {
                (S::Conflict, vec![F::WriteCrashJournal, F::ShowStatus(SaveStatus::Conflict)])
            }

            // ── RetryWait ── (edits keep accumulating in the editor; the next save carries them)
            (S::RetryWait { attempt, retry_at }, E::Tick { now }) => {
                if now >= retry_at {
                    start(attempt.saturating_add(1))
                } else {
                    (state.clone(), vec![])
                }
            }
            (S::RetryWait { attempt, .. }, E::Flush) => start(attempt.saturating_add(1)),
            (S::RetryWait { .. }, E::Edited { .. }) => (state.clone(), vec![]),

            // ── GaveUp ── only an explicit user retry restarts saving
            (S::GaveUp { .. }, E::Flush) => start(1),
            (S::GaveUp { .. }, E::Edited { .. } | E::Tick { .. }) => (state.clone(), vec![F::WriteCrashJournal]),

            // ── Conflict ──
            (S::Conflict, E::ConflictResolved { now }) => (S::Dirty { first_edit: *now, last_edit: *now }, vec![]),
            (S::Conflict, E::Edited { .. } | E::Tick { .. } | E::Flush) => (S::Conflict, vec![]),

            _ => return Self::reject(state, event),
        })
    }
}

impl StateMachine for Autosave {
    const NAME: &'static str = "autosave";
    type State = AutosaveState;
    type Event = AutosaveEvent;
    type Effect = AutosaveEffect;

    fn transition(state: &AutosaveState, event: &AutosaveEvent) -> Transition<AutosaveState, AutosaveEffect> {
        Self::transition_with(&AutosavePolicy::default(), state, event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use AutosaveEvent as E;
    use AutosaveState as S;

    fn t(ms: i64) -> Timestamp {
        Timestamp(ms)
    }

    fn run(events: &[E]) -> (S, Vec<AutosaveEffect>) {
        let mut s = S::Clean;
        let mut all = vec![];
        for e in events {
            let (n, fx) = Autosave::transition(&s, e).unwrap();
            s = n;
            all.extend(fx);
        }
        (s, all)
    }

    #[test]
    fn sm_autosave_debounces_until_idle() {
        let (s, fx) = run(&[E::Edited { now: t(0) }, E::Edited { now: t(300) }, E::Tick { now: t(800) }]);
        assert!(matches!(s, S::Dirty { .. }), "only 500ms idle");
        assert!(!fx.contains(&AutosaveEffect::StartSave));
        let (s, fx) = Autosave::transition(&s, &E::Tick { now: t(900) }).unwrap();
        assert_eq!(s, S::Saving { attempt: 1, edited_during: false });
        assert!(fx.contains(&AutosaveEffect::StartSave));
    }

    #[test]
    fn sm_autosave_max_wait_forces_save_during_continuous_typing() {
        let mut events: Vec<E> = (0..=50).map(|i| E::Edited { now: t(i * 100) }).collect();
        events.push(E::Tick { now: t(5_000) });
        let (s, _) = run(&events);
        assert!(matches!(s, S::Saving { .. }));
    }

    #[test]
    fn sm_autosave_edit_during_save_is_not_lost() {
        let (s, _) =
            run(&[E::Edited { now: t(0) }, E::Flush, E::Edited { now: t(10) }, E::SaveSucceeded { now: t(20) }]);
        assert!(matches!(s, S::Dirty { .. }), "must save again, got {s:?}");
    }

    #[test]
    fn sm_autosave_retries_with_backoff_then_gives_up() {
        let p = AutosavePolicy::default();
        let mut s = S::Saving { attempt: 1, edited_during: false };
        let mut now = 0;
        for attempt in 1..p.max_attempts {
            let (n, fx) = Autosave::transition(&s, &E::SaveFailed { now: t(now) }).unwrap();
            assert!(fx.contains(&AutosaveEffect::WriteCrashJournal));
            let S::RetryWait { retry_at, .. } = n else { panic!("expected RetryWait, got {n:?}") };
            assert_eq!(retry_at, t(now + p.backoff_ms(attempt)));
            // Not due yet → stays.
            assert_eq!(Autosave::transition(&n, &E::Tick { now: t(now) }).unwrap().0, n);
            now = retry_at.0;
            s = Autosave::transition(&n, &E::Tick { now: t(now) }).unwrap().0;
            assert_eq!(s, S::Saving { attempt: attempt + 1, edited_during: false });
        }
        let (s, fx) = Autosave::transition(&s, &E::SaveFailed { now: t(now) }).unwrap();
        assert_eq!(s, S::GaveUp { attempt: p.max_attempts });
        assert!(fx.contains(&AutosaveEffect::ShowStatus(SaveStatus::NotSaved)));
        // User clicks "Retry".
        assert_eq!(Autosave::transition(&s, &E::Flush).unwrap().0, S::Saving { attempt: 1, edited_during: false });
    }

    #[test]
    fn sm_autosave_backoff_is_capped() {
        let p = AutosavePolicy::default();
        assert_eq!(p.backoff_ms(1), 500);
        assert_eq!(p.backoff_ms(2), 1_000);
        assert_eq!(p.backoff_ms(u32::MAX), 30_000);
    }

    #[test]
    fn sm_autosave_conflict_path() {
        let (s, _) = run(&[E::Edited { now: t(0) }, E::Flush, E::ConflictDetected]);
        assert_eq!(s, S::Conflict);
        let (s, _) = Autosave::transition(&s, &E::ConflictResolved { now: t(5) }).unwrap();
        assert!(matches!(s, S::Dirty { .. }));
    }

    #[test]
    fn sm_autosave_rejects_results_without_a_save_in_flight() {
        for s in [S::Clean, S::Dirty { first_edit: t(0), last_edit: t(0) }, S::Conflict] {
            assert!(Autosave::transition(&s, &E::SaveSucceeded { now: t(0) }).is_err());
            assert!(Autosave::transition(&s, &E::SaveFailed { now: t(0) }).is_err());
        }
    }

    fn arb_event() -> impl Strategy<Value = E> {
        let ts = (0i64..100_000).prop_map(Timestamp);
        prop_oneof![
            ts.clone().prop_map(|now| E::Edited { now }),
            ts.clone().prop_map(|now| E::Tick { now }),
            Just(E::Flush),
            ts.clone().prop_map(|now| E::SaveSucceeded { now }),
            ts.clone().prop_map(|now| E::SaveFailed { now }),
            Just(E::ConflictDetected),
            ts.prop_map(|now| E::ConflictResolved { now }),
        ]
    }

    proptest! {
        /// SM-AUTOSAVE-PROP: random sequences never panic, and an edit is never
        /// dropped: after any Edited, we only reach Clean through a SaveSucceeded
        /// for a save that started after that edit.
        #[test]
        fn sm_autosave_never_forgets_an_edit(events in proptest::collection::vec(arb_event(), 0..200)) {
            let mut s = S::Clean;
            let mut unsaved = false;          // edits not yet covered by a started save
            let mut in_flight_covers = false; // the current save includes all edits
            for e in &events {
                let Ok((next, fx)) = Autosave::transition(&s, e) else { continue };
                if matches!(e, E::Edited { .. }) {
                    unsaved = true;
                    in_flight_covers = false;
                }
                if fx.contains(&AutosaveEffect::StartSave) {
                    in_flight_covers = true;
                    unsaved = false;
                }
                if next == S::Clean && !matches!(s, S::Clean) {
                    prop_assert!(!unsaved && in_flight_covers, "reached Clean with unsaved edits: {:?} -> {:?}", s, e);
                }
                s = next;
            }
        }
    }
}
