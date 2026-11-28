//! Runs any [`StateMachine`] and logs every transition.
//!
//! Composition: the domain machine stays pure; this wrapper adds observability.
//! Invalid events are logged at WARN and leave the state unchanged — the app
//! never panics because of an unexpected event ordering.

use notebook_domain::machines::{StateMachine, TransitionError};
use std::fmt::Debug;
use tracing::{trace, warn};

pub struct TracedMachine<M: StateMachine> {
    state: M::State,
    /// Distinguishes instances in logs (e.g. the page id for autosave).
    instance: String,
}

impl<M: StateMachine> TracedMachine<M> {
    pub fn new(initial: M::State, instance: impl Into<String>) -> Self {
        Self { state: initial, instance: instance.into() }
    }

    pub fn state(&self) -> &M::State {
        &self.state
    }

    /// Apply an event; returns the effects to execute.
    pub fn fire(&mut self, event: M::Event) -> Result<Vec<M::Effect>, TransitionError>
    where
        M::Event: Debug,
    {
        match M::transition(&self.state, &event) {
            Ok((next, effects)) => {
                trace!(
                    machine = M::NAME,
                    instance = %self.instance,
                    from = ?self.state,
                    event = ?event,
                    to = ?next,
                    effects = ?effects,
                    "state transition"
                );
                self.state = next;
                Ok(effects)
            }
            Err(e) => {
                warn!(machine = M::NAME, instance = %self.instance, error = %e, "rejected state transition");
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notebook_domain::machines::recycle::{RecycleEvent, RecycleItem, RecycleState};
    use notebook_domain::Timestamp;

    #[test]
    fn sm_runner_keeps_state_on_invalid_event() {
        let mut m = TracedMachine::<RecycleItem>::new(RecycleState::Active, "p1");
        assert!(m.fire(RecycleEvent::PurgeNow).is_err());
        assert_eq!(*m.state(), RecycleState::Active);
        m.fire(RecycleEvent::Delete { now: Timestamp(1) }).unwrap();
        assert_eq!(*m.state(), RecycleState::Deleted { at: Timestamp(1) });
    }
}
