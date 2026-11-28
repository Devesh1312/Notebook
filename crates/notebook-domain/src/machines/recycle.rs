//! Machine #12 — Recycle-bin item (page or section).
//!
//! ```text
//! Active ─Delete(t)─▶ Deleted(t) ─Restore─▶ Active
//!                         └─Purge(now ≥ t + 60d) | PurgeNow─▶ Purged (terminal)
//! ```

use super::{StateMachine, Transition};
use crate::{entities::RECYCLE_RETENTION_DAYS, Timestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecycleState {
    Active,
    Deleted { at: Timestamp },
    Purged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecycleEvent {
    Delete {
        now: Timestamp,
    },
    Restore {
        parent_exists: bool,
    },
    /// Periodic sweep (on file open).
    Sweep {
        now: Timestamp,
    },
    /// User "Empty recycle bin" / "Delete permanently".
    PurgeNow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecycleEffect {
    MarkDeleted(Timestamp),
    ClearDeleted,
    /// Parent was deleted meanwhile: re-home into a "Restored" section.
    MoveToRestoredSection,
    DeletePermanently,
}

pub struct RecycleItem;

impl StateMachine for RecycleItem {
    const NAME: &'static str = "recycle-item";
    type State = RecycleState;
    type Event = RecycleEvent;
    type Effect = RecycleEffect;

    fn transition(state: &RecycleState, event: &RecycleEvent) -> Transition<RecycleState, RecycleEffect> {
        use RecycleEffect as F;
        use RecycleEvent as E;
        use RecycleState as S;

        Ok(match (*state, *event) {
            (S::Active, E::Delete { now }) => (S::Deleted { at: now }, vec![F::MarkDeleted(now)]),
            (S::Active, E::Sweep { .. }) => (S::Active, vec![]),
            (S::Deleted { .. }, E::Restore { parent_exists: true }) => (S::Active, vec![F::ClearDeleted]),
            (S::Deleted { .. }, E::Restore { parent_exists: false }) => {
                (S::Active, vec![F::ClearDeleted, F::MoveToRestoredSection])
            }
            (S::Deleted { at }, E::Sweep { now }) => {
                if now.millis_since(at) >= RECYCLE_RETENTION_DAYS * Timestamp::MS_PER_DAY {
                    (S::Purged, vec![F::DeletePermanently])
                } else {
                    (*state, vec![])
                }
            }
            (S::Deleted { .. }, E::PurgeNow) => (S::Purged, vec![F::DeletePermanently]),
            // Deleting an already-deleted item keeps the *original* timestamp.
            (S::Deleted { .. }, E::Delete { .. }) => (*state, vec![]),
            _ => return Self::reject(state, event),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RecycleEvent as E;
    use RecycleState as S;

    const DAY: i64 = Timestamp::MS_PER_DAY;

    #[test]
    fn sm_recycle_delete_restore_roundtrip() {
        let (s, _) = RecycleItem::transition(&S::Active, &E::Delete { now: Timestamp(5) }).unwrap();
        assert_eq!(s, S::Deleted { at: Timestamp(5) });
        let (s, fx) = RecycleItem::transition(&s, &E::Restore { parent_exists: false }).unwrap();
        assert_eq!(s, S::Active);
        assert!(fx.contains(&RecycleEffect::MoveToRestoredSection));
    }

    #[test]
    fn sm_recycle_sweep_respects_retention() {
        let s = S::Deleted { at: Timestamp(0) };
        assert_eq!(RecycleItem::transition(&s, &E::Sweep { now: Timestamp(59 * DAY) }).unwrap().0, s);
        assert_eq!(RecycleItem::transition(&s, &E::Sweep { now: Timestamp(60 * DAY) }).unwrap().0, S::Purged);
    }

    #[test]
    fn sm_recycle_purged_is_terminal() {
        for e in [
            E::Delete { now: Timestamp(0) },
            E::Restore { parent_exists: true },
            E::Sweep { now: Timestamp(0) },
            E::PurgeNow,
        ] {
            assert!(RecycleItem::transition(&S::Purged, &e).is_err(), "{e:?}");
        }
    }

    #[test]
    fn sm_recycle_redelete_keeps_original_time() {
        let s = S::Deleted { at: Timestamp(1) };
        assert_eq!(RecycleItem::transition(&s, &E::Delete { now: Timestamp(99) }).unwrap().0, s);
    }

    #[test]
    fn sm_recycle_cannot_restore_or_purge_active() {
        assert!(RecycleItem::transition(&S::Active, &E::Restore { parent_exists: true }).is_err());
        assert!(RecycleItem::transition(&S::Active, &E::PurgeNow).is_err());
    }
}
