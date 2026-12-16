//! Verify worklist frontier updates in isolation.
use super::interface::WorklistTraversalServicePort;
use super::interface::WorklistTraversalSessionServicePort as _;
use super::schema::{Emission, HeldState};
use super::schema::{Scheduled, Traversal};
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use crate::run::service_test::{Calls, ScanRecorder};
use instrumentation::recording::Recorder;

fn check<B>(worker: &B)
where
    B: WorklistTraversalServicePort<Policy = ScanRecorder>,
{
    assert_eq!(worker.traversal_policy().scope, "traversal");
    let mut storage = Traversal::default();
    let mut traversal = B::Session::from((worker.traversal_policy(), &mut storage));
    let bottom = StateId(0);
    let reached = StateId(1);
    let origin = 10.into();
    let initial = HeldState::Known(bottom);
    assert_ne!(traversal.state(origin), initial);
    traversal.start(0.into(), origin, bottom);
    assert_eq!(traversal.state(origin), initial);
    assert_eq!(traversal.next(), Scheduled::Root(0.into()));
    assert_eq!(traversal.next(), Scheduled::Complete);
    assert_eq!(
        traversal.record_transition(1.into(), 20.into(), bottom, reached),
        Emission::Emit(reached)
    );
    assert_eq!(traversal.next(), Scheduled::Target(1.into()));
    assert_eq!(traversal.state(20.into()), HeldState::Known(reached));
    assert_eq!(
        traversal.record_transition(1.into(), 20.into(), bottom, reached),
        Emission::Duplicate
    );
    assert_eq!(traversal.next(), Scheduled::Complete);
    // A different physical edge still emits the same state, without another visit.
    assert_eq!(
        traversal.record_transition(2.into(), 20.into(), bottom, reached),
        Emission::Emit(reached)
    );
    assert_eq!(traversal.next(), Scheduled::Complete);
    let higher = StateId(2);
    assert_eq!(
        traversal.record_transition(1.into(), 20.into(), bottom, higher),
        Emission::Emit(higher)
    );
    assert_eq!(traversal.state(20.into()), HeldState::Known(higher));
    // Starting over must discard the still-pending target, held state and emission set.
    traversal.start(3.into(), origin, bottom);
    assert_eq!(traversal.next(), Scheduled::Root(3.into()));
    assert_eq!(traversal.next(), Scheduled::Complete);
    assert_eq!(traversal.state(20.into()), HeldState::Unvisited);
    assert_eq!(
        traversal.record_transition(1.into(), 20.into(), bottom, reached),
        Emission::Emit(reached)
    );
}
#[test]
fn schedules_increasing_states_and_deduplicates_transitions() {
    let events = Recorder::default();
    check(&super::factory::new(ScanRecorder {
        scope: "traversal",
        events: events.clone(),
    }));
    assert_eq!(
        events,
        Calls(
            "ryo_operators::operator_catalog::concepts::worklist_traversal::service::start",
            2
        )
    );
}
