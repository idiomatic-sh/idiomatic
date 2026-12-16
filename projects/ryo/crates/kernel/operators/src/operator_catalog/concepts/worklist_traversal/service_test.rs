//! Verify worklist frontier updates in isolation.
use super::interface::WorklistTraversalServicePort;
use super::interface::WorklistTraversalSessionServicePort;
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
    check_schedule(&mut traversal);
}

fn check_schedule(traversal: &mut impl WorklistTraversalSessionServicePort) {
    let bottom = StateId(0);
    let reached = StateId(1);
    let origin = 10.into();
    let initial = HeldState::Known(bottom);
    assert_eq!(traversal.next(), Scheduled::Complete);
    assert_eq!(traversal.state(origin), HeldState::Unvisited);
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
    assert_eq!(traversal.next(), Scheduled::Target(1.into()));
    // Discovery order disagrees with both row ordinal and held state.
    assert_eq!(
        traversal.record_transition(4.into(), 40.into(), bottom, higher),
        Emission::Emit(higher)
    );
    assert_eq!(
        traversal.record_transition(0.into(), 30.into(), bottom, reached),
        Emission::Emit(reached)
    );
    assert_eq!(traversal.next(), Scheduled::Target(4.into()));
    assert_eq!(traversal.next(), Scheduled::Target(0.into()));
    assert_eq!(traversal.next(), Scheduled::Complete);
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

/// Two frontiers opened on the same worker keep their own queues and emission sets.
#[test]
fn reborrowing_preserves_only_the_selected_frontier() {
    let events = Recorder::default();
    check_frontiers(&super::factory::new(ScanRecorder {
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

fn check_frontiers<B>(worker: &B)
where
    B: WorklistTraversalServicePort,
{
    let policy = worker.traversal_policy();
    let mut first = Traversal::default();
    let mut second = Traversal::default();
    let bottom = StateId(0);
    let reached = StateId(1);
    let origin = 10.into();
    let target = 20.into();
    let edge = 7.into();
    B::Session::from((policy, &mut first)).start(2.into(), origin, bottom);
    assert_eq!(
        B::Session::from((policy, &mut first)).state(origin),
        HeldState::Known(bottom)
    );
    assert_eq!(
        B::Session::from((policy, &mut first)).record_transition(edge, target, bottom, reached),
        Emission::Emit(reached)
    );
    B::Session::from((policy, &mut second)).start(9.into(), origin, reached);
    assert_eq!(
        B::Session::from((policy, &mut second)).state(target),
        HeldState::Unvisited
    );
    assert_eq!(
        B::Session::from((policy, &mut first)).state(target),
        HeldState::Known(reached)
    );
    assert_eq!(
        B::Session::from((policy, &mut first)).record_transition(edge, target, bottom, reached),
        Emission::Duplicate
    );
    assert_eq!(
        B::Session::from((policy, &mut second)).record_transition(edge, target, bottom, reached),
        Emission::Emit(reached)
    );
    assert_eq!(
        B::Session::from((policy, &mut second)).next(),
        Scheduled::Root(9.into())
    );
    assert_eq!(
        B::Session::from((policy, &mut first)).next(),
        Scheduled::Root(2.into())
    );
    assert_eq!(
        B::Session::from((policy, &mut first)).next(),
        Scheduled::Target(edge)
    );
    assert_eq!(
        B::Session::from((policy, &mut first)).next(),
        Scheduled::Complete
    );
    assert_eq!(
        B::Session::from((policy, &mut second)).next(),
        Scheduled::Target(edge)
    );
}
