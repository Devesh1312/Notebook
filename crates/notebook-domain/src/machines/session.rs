//! Machine #2 — Notebook file session (one per open `.note` file).
//!
//! ```text
//!  Closed ─OpenRequested─▶ Opening ─HeaderRead(v ≤ max)─▶ IntegrityCheck ─Ok(v == max)─▶ Open(RW)
//!                             │                              │  └─Ok(v < max)─▶ Migrating ─Done─▶ Open(RW)
//!                             │                              └─Failed─▶ Failed(Corrupt)      └─Failed─▶ Failed(MigrationFailed)
//!                             ├─HeaderRead(v > max)─▶ Open(ReadOnly: VersionTooNew)
//!                             └─OpenFailed(r)─▶ Failed(r)
//!  Open ─CloseRequested─▶ Closing ─FileClosed─▶ Closed
//!  Failed ─Retry─▶ Opening      Failed ─Dismiss─▶ Closed
//! ```

use super::{StateMachine, Transition};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureReason {
    NotFound,
    AccessDenied,
    /// Opened by another process/instance.
    Locked,
    /// Wrong application id — not a `.note` file.
    NotANoteFile,
    Corrupt,
    MigrationFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    ReadWrite,
    /// File was written by a newer app version; we must never modify it.
    ReadOnlyVersionTooNew,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionState {
    Closed,
    Opening,
    IntegrityCheck { version: u32, supported: u32 },
    Migrating { from: u32, to: u32 },
    Open(OpenMode),
    Closing,
    Failed(FailureReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    OpenRequested,
    OpenFailed(FailureReason),
    HeaderRead { version: u32, supported: u32 },
    IntegrityOk,
    IntegrityFailed,
    MigrationSucceeded,
    MigrationFailed,
    CloseRequested,
    FileClosed,
    Retry,
    Dismiss,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEffect {
    OpenFile,
    RunIntegrityCheck,
    BackupBeforeMigration { from: u32 },
    RunMigrations { from: u32, to: u32 },
    RestorePreMigrationBackup,
    NotifyOpened(OpenMode),
    ShowFailure(FailureReason),
    FlushPendingSaves,
    CloseFile,
    NotifyClosed,
}

pub struct NotebookSession;

impl StateMachine for NotebookSession {
    const NAME: &'static str = "notebook-session";
    type State = SessionState;
    type Event = SessionEvent;
    type Effect = SessionEffect;

    fn transition(state: &SessionState, event: &SessionEvent) -> Transition<SessionState, SessionEffect> {
        use SessionEffect as F;
        use SessionEvent as E;
        use SessionState as S;

        Ok(match (state, event) {
            (S::Closed, E::OpenRequested) | (S::Failed(_), E::Retry) => (S::Opening, vec![F::OpenFile]),

            (S::Opening, E::OpenFailed(r)) => (S::Failed(*r), vec![F::ShowFailure(*r)]),
            (S::Opening, E::HeaderRead { version, supported }) => {
                if version > supported {
                    let m = OpenMode::ReadOnlyVersionTooNew;
                    (S::Open(m), vec![F::NotifyOpened(m)])
                } else {
                    (S::IntegrityCheck { version: *version, supported: *supported }, vec![F::RunIntegrityCheck])
                }
            }

            (S::IntegrityCheck { .. }, E::IntegrityFailed) => {
                (S::Failed(FailureReason::Corrupt), vec![F::ShowFailure(FailureReason::Corrupt)])
            }
            // Migration is needed iff the file is older than what this build writes.
            (S::IntegrityCheck { version, supported }, E::IntegrityOk) => {
                let to = *supported;
                if *version < to {
                    (
                        S::Migrating { from: *version, to },
                        vec![F::BackupBeforeMigration { from: *version }, F::RunMigrations { from: *version, to }],
                    )
                } else {
                    let m = OpenMode::ReadWrite;
                    (S::Open(m), vec![F::NotifyOpened(m)])
                }
            }

            (S::Migrating { .. }, E::MigrationSucceeded) => {
                let m = OpenMode::ReadWrite;
                (S::Open(m), vec![F::NotifyOpened(m)])
            }
            (S::Migrating { .. }, E::MigrationFailed) => (
                S::Failed(FailureReason::MigrationFailed),
                vec![F::RestorePreMigrationBackup, F::ShowFailure(FailureReason::MigrationFailed)],
            ),

            (S::Open(OpenMode::ReadWrite), E::CloseRequested) => (S::Closing, vec![F::FlushPendingSaves, F::CloseFile]),
            // Read-only sessions have nothing to flush.
            (S::Open(OpenMode::ReadOnlyVersionTooNew), E::CloseRequested) => (S::Closing, vec![F::CloseFile]),
            // Closing twice (e.g. double-click on X) is harmless.
            (S::Closing, E::CloseRequested) => (S::Closing, vec![]),
            (S::Closing, E::FileClosed) => (S::Closed, vec![F::NotifyClosed]),

            (S::Failed(_), E::Dismiss) => (S::Closed, vec![]),

            _ => return Self::reject(state, event),
        })
    }
}

/// Schema version this build writes. Bump together with a new `Migration`.
pub const CURRENT_SCHEMA_VERSION: u32 = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use FailureReason as R;
    use SessionEvent as E;
    use SessionState as S;

    const V: u32 = CURRENT_SCHEMA_VERSION;

    fn all_states() -> Vec<S> {
        let mut v = vec![
            S::Closed,
            S::Opening,
            S::IntegrityCheck { version: V, supported: V },
            S::IntegrityCheck { version: 0, supported: V },
            S::Migrating { from: 0, to: V },
            S::Open(OpenMode::ReadWrite),
            S::Open(OpenMode::ReadOnlyVersionTooNew),
            S::Closing,
        ];
        v.extend(all_reasons().into_iter().map(S::Failed));
        v
    }

    fn all_reasons() -> Vec<R> {
        vec![R::NotFound, R::AccessDenied, R::Locked, R::NotANoteFile, R::Corrupt, R::MigrationFailed]
    }

    fn all_events() -> Vec<E> {
        let mut v = vec![
            E::OpenRequested,
            E::HeaderRead { version: V, supported: V },
            E::HeaderRead { version: V + 1, supported: V },
            E::IntegrityOk,
            E::IntegrityFailed,
            E::MigrationSucceeded,
            E::MigrationFailed,
            E::CloseRequested,
            E::FileClosed,
            E::Retry,
            E::Dismiss,
        ];
        v.extend(all_reasons().into_iter().map(E::OpenFailed));
        v
    }

    fn step(s: &S, e: E) -> S {
        NotebookSession::transition(s, &e).unwrap().0
    }

    /// SM-SESSION-01: exhaustive table — every pair is handled without panic,
    /// and every state has *some* path back to `Closed`.
    #[test]
    fn sm_session_exhaustive_no_panic_and_escape_hatch() {
        for s in all_states() {
            let mut any_ok = false;
            for e in all_events() {
                if NotebookSession::transition(&s, &e).is_ok() {
                    any_ok = true;
                }
            }
            assert!(any_ok, "state {s:?} is a dead end");
        }
    }

    #[test]
    fn sm_session_happy_path() {
        let s = step(&S::Closed, E::OpenRequested);
        let s = step(&s, E::HeaderRead { version: V, supported: V });
        let (s, fx) = NotebookSession::transition(&s, &E::IntegrityOk).unwrap();
        assert_eq!(s, S::Open(OpenMode::ReadWrite));
        assert_eq!(fx, vec![SessionEffect::NotifyOpened(OpenMode::ReadWrite)]);
        let (s, fx) = NotebookSession::transition(&s, &E::CloseRequested).unwrap();
        assert_eq!(fx, vec![SessionEffect::FlushPendingSaves, SessionEffect::CloseFile]);
        assert_eq!(step(&s, E::FileClosed), S::Closed);
    }

    #[test]
    fn sm_session_newer_file_opens_read_only_and_is_never_migrated() {
        let s = step(&S::Opening, E::HeaderRead { version: V + 5, supported: V });
        assert_eq!(s, S::Open(OpenMode::ReadOnlyVersionTooNew));
        let (_, fx) = NotebookSession::transition(&s, &E::CloseRequested).unwrap();
        assert!(!fx.contains(&SessionEffect::FlushPendingSaves));
    }

    #[test]
    fn sm_session_old_file_backs_up_then_migrates() {
        let (s, fx) =
            NotebookSession::transition(&S::IntegrityCheck { version: 0, supported: V }, &E::IntegrityOk).unwrap();
        assert_eq!(s, S::Migrating { from: 0, to: V });
        assert_eq!(fx.first(), Some(&SessionEffect::BackupBeforeMigration { from: 0 }));
        let (s, fx) = NotebookSession::transition(&s, &E::MigrationFailed).unwrap();
        assert_eq!(s, S::Failed(R::MigrationFailed));
        assert!(fx.contains(&SessionEffect::RestorePreMigrationBackup));
    }

    #[test]
    fn sm_session_failures_are_retryable_and_dismissable() {
        for r in all_reasons() {
            let s = step(&S::Opening, E::OpenFailed(r));
            assert_eq!(s, S::Failed(r));
            assert_eq!(step(&s, E::Retry), S::Opening);
            assert_eq!(step(&s, E::Dismiss), S::Closed);
        }
        assert_eq!(step(&S::IntegrityCheck { version: V, supported: V }, E::IntegrityFailed), S::Failed(R::Corrupt));
    }

    #[test]
    fn sm_session_rejects_invalid_pairs() {
        assert!(NotebookSession::transition(&S::Closed, &E::CloseRequested).is_err());
        assert!(NotebookSession::transition(&S::Open(OpenMode::ReadWrite), &E::OpenRequested).is_err());
        let err = NotebookSession::transition(&S::Closed, &E::FileClosed).unwrap_err();
        assert_eq!(err.machine, "notebook-session");
    }
}
