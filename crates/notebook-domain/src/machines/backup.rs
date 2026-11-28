//! Machine #13 — Automatic backup (one run per open notebook).
//!
//! ```text
//! Idle ─Check(now, last)─▶ Idle            (backup is fresh)
//!                       └▶ Copying ─Copied─▶ Rotating ─Rotated─▶ Idle
//!                              └─Failed─▶ Failed ─Check─▶ … (retried next time)
//! ```
//! Backups never block editing: the runner executes `Copy` at an idle moment.

use super::{StateMachine, Transition};
use crate::Timestamp;

/// One backup per day, keep the newest 7.
pub const BACKUP_INTERVAL_MS: i64 = Timestamp::MS_PER_DAY;
pub const BACKUPS_TO_KEEP: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupState {
    Idle,
    Copying,
    Rotating,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupEvent {
    /// `last` = time of the newest existing backup, if any.
    Check {
        now: Timestamp,
        last: Option<Timestamp>,
    },
    Copied,
    Rotated,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupEffect {
    Copy,
    Rotate { keep: usize },
    LogFailure,
}

pub struct Backup;

impl StateMachine for Backup {
    const NAME: &'static str = "backup";
    type State = BackupState;
    type Event = BackupEvent;
    type Effect = BackupEffect;

    fn transition(state: &BackupState, event: &BackupEvent) -> Transition<BackupState, BackupEffect> {
        use BackupEffect as F;
        use BackupEvent as E;
        use BackupState as S;
        Ok(match (*state, *event) {
            (S::Idle | S::Failed, E::Check { now, last }) => {
                let due = last.is_none_or(|l| now.millis_since(l) >= BACKUP_INTERVAL_MS);
                if due {
                    (S::Copying, vec![F::Copy])
                } else {
                    (S::Idle, vec![])
                }
            }
            (S::Copying, E::Copied) => (S::Rotating, vec![F::Rotate { keep: BACKUPS_TO_KEEP }]),
            (S::Rotating, E::Rotated) => (S::Idle, vec![]),
            (S::Copying | S::Rotating, E::Failed) => (S::Failed, vec![F::LogFailure]),
            // A second check while a backup runs is ignored.
            (S::Copying | S::Rotating, E::Check { .. }) => (*state, vec![]),
            _ => return Self::reject(state, event),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BackupEvent as E;
    use BackupState as S;

    const DAY: i64 = Timestamp::MS_PER_DAY;

    #[test]
    fn sm_backup_first_run_and_daily_cadence() {
        let (s, fx) = Backup::transition(&S::Idle, &E::Check { now: Timestamp(0), last: None }).unwrap();
        assert_eq!((s, fx), (S::Copying, vec![BackupEffect::Copy]));
        let fresh = E::Check { now: Timestamp(DAY - 1), last: Some(Timestamp(0)) };
        assert_eq!(Backup::transition(&S::Idle, &fresh).unwrap().0, S::Idle);
        let due = E::Check { now: Timestamp(DAY), last: Some(Timestamp(0)) };
        assert_eq!(Backup::transition(&S::Idle, &due).unwrap().0, S::Copying);
    }

    #[test]
    fn sm_backup_copy_rotate_and_failure_is_retryable() {
        let (s, fx) = Backup::transition(&S::Copying, &E::Copied).unwrap();
        assert_eq!((s, fx), (S::Rotating, vec![BackupEffect::Rotate { keep: 7 }]));
        assert_eq!(Backup::transition(&s, &E::Rotated).unwrap().0, S::Idle);
        let (s, fx) = Backup::transition(&S::Copying, &E::Failed).unwrap();
        assert_eq!((s, fx), (S::Failed, vec![BackupEffect::LogFailure]));
        assert_eq!(Backup::transition(&s, &E::Check { now: Timestamp(0), last: None }).unwrap().0, S::Copying);
    }

    #[test]
    fn sm_backup_exhaustive_never_panics_and_rejects_stray_results() {
        let states = [S::Idle, S::Copying, S::Rotating, S::Failed];
        let events = [E::Check { now: Timestamp(0), last: None }, E::Copied, E::Rotated, E::Failed];
        for s in states {
            for e in events {
                let _ = Backup::transition(&s, &e);
            }
        }
        assert!(Backup::transition(&S::Idle, &E::Copied).is_err());
        assert!(Backup::transition(&S::Idle, &E::Failed).is_err());
    }
}
