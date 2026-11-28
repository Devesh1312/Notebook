//! Machine #14 — External open request (double-clicked `.note` file, second
//! app instance, File → Open).
//!
//! ```text
//! Received ─Validated(not .note)─▶ Rejected
//!          ─Validated(already open)─▶ Done   [Focus]
//!          ─Validated(new)─▶ Opening [Open] ─Opened─▶ Done [Focus]
//!                                          ─Failed─▶ Rejected [ShowError]
//! ```

use super::{StateMachine, Transition};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenRequestState {
    Received,
    Opening,
    Done,
    Rejected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenRequestEvent {
    Validated { is_note_file: bool, already_open: bool },
    Opened,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenRequestEffect {
    Open,
    FocusWindow,
    SelectNotebook,
    ShowNotANoteFile,
    ShowOpenError,
}

pub struct ExternalOpen;

impl StateMachine for ExternalOpen {
    const NAME: &'static str = "external-open";
    type State = OpenRequestState;
    type Event = OpenRequestEvent;
    type Effect = OpenRequestEffect;

    fn transition(
        state: &OpenRequestState,
        event: &OpenRequestEvent,
    ) -> Transition<OpenRequestState, OpenRequestEffect> {
        use OpenRequestEffect as F;
        use OpenRequestEvent as E;
        use OpenRequestState as S;
        Ok(match (*state, *event) {
            (S::Received, E::Validated { is_note_file: false, .. }) => {
                (S::Rejected, vec![F::FocusWindow, F::ShowNotANoteFile])
            }
            (S::Received, E::Validated { is_note_file: true, already_open: true }) => {
                (S::Done, vec![F::FocusWindow, F::SelectNotebook])
            }
            (S::Received, E::Validated { is_note_file: true, already_open: false }) => (S::Opening, vec![F::Open]),
            (S::Opening, E::Opened) => (S::Done, vec![F::FocusWindow, F::SelectNotebook]),
            (S::Opening, E::Failed) => (S::Rejected, vec![F::FocusWindow, F::ShowOpenError]),
            _ => return Self::reject(state, event),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use OpenRequestEvent as E;
    use OpenRequestState as S;

    #[test]
    fn sm_external_open_paths() {
        let v = |n, o| E::Validated { is_note_file: n, already_open: o };
        assert_eq!(ExternalOpen::transition(&S::Received, &v(false, false)).unwrap().0, S::Rejected);
        assert_eq!(ExternalOpen::transition(&S::Received, &v(true, true)).unwrap().0, S::Done);
        let (s, fx) = ExternalOpen::transition(&S::Received, &v(true, false)).unwrap();
        assert_eq!((s, fx), (S::Opening, vec![OpenRequestEffect::Open]));
        assert_eq!(ExternalOpen::transition(&s, &E::Opened).unwrap().0, S::Done);
        let (s, fx) = ExternalOpen::transition(&S::Opening, &E::Failed).unwrap();
        assert_eq!(s, S::Rejected);
        assert!(fx.contains(&OpenRequestEffect::ShowOpenError));
    }

    #[test]
    fn sm_external_open_terminal_states_reject_everything() {
        for s in [S::Done, S::Rejected] {
            for e in [E::Validated { is_note_file: true, already_open: false }, E::Opened, E::Failed] {
                assert!(ExternalOpen::transition(&s, &e).is_err());
            }
        }
    }
}
