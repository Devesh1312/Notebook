//! State machines.
//!
//! Every machine implements [`StateMachine`]: a *pure* transition function
//! `(state, event) -> Result<(next_state, effects), TransitionError>`.
//! Effects are data, interpreted by the application layer, which keeps the
//! domain free of I/O and lets tests enumerate every (state × event) pair.
//!
//! Rules every machine follows:
//! * Invalid pairs return `TransitionError` — never panic.
//! * Harmless "ticks" in states that don't care are accepted as no-ops.
//! * There is no state from which the app cannot exit or recover.
//!
//! Catalogue (see docs/state-machines.md):
//! 1. [`lifecycle`] — app lifecycle
//! 2. [`session`]   — notebook file session
//! 3. [`autosave`]  — page save / autosave
//! 8. [`theme`]     — theme resolution
//! 12. [`recycle`]  — recycle-bin item
//! 13. [`backup`]   — automatic backup
//! 14. [`external_open`] — open request from Explorer / second instance
//!
//! Machines 4–7, 9–11, 13 and 14 are added in their own milestones (see plan).

pub mod autosave;
pub mod backup;
pub mod external_open;
pub mod lifecycle;
pub mod recycle;
pub mod session;
pub mod theme;

use std::fmt::Debug;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{machine}: event `{event}` is not valid in state `{state}`")]
pub struct TransitionError {
    pub machine: &'static str,
    pub state: String,
    pub event: String,
}

pub type Transition<S, F> = Result<(S, Vec<F>), TransitionError>;

pub trait StateMachine {
    const NAME: &'static str;
    type State: Clone + Debug + PartialEq;
    type Event: Clone + Debug;
    type Effect: Clone + Debug + PartialEq;

    fn transition(state: &Self::State, event: &Self::Event) -> Transition<Self::State, Self::Effect>;

    /// Helper for implementations.
    fn reject(state: &Self::State, event: &Self::Event) -> Transition<Self::State, Self::Effect> {
        Err(TransitionError { machine: Self::NAME, state: format!("{state:?}"), event: format!("{event:?}") })
    }
}
