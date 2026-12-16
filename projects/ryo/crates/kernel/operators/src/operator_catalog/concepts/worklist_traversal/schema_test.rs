//! Verify worklist frontier updates in isolation.
use super::interface::WorklistTraversalServicePort;
use super::schema::{Scheduled, Traversal};
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;

fn check(traversal: &mut impl WorklistTraversalServicePort) {
    let bottom = StateId(0);
    let reached = StateId(1);
    traversal.start(0.into(), 10.into(), bottom);
    assert!(matches!(traversal.next(),Some(Scheduled::Root(row)) if u32::from(row)==0));
    assert_eq!(traversal.state(10.into()), Some(bottom));
    assert_eq!(
        traversal.reach(1.into(), 20.into(), bottom, reached),
        Some(reached)
    );
    assert!(matches!(traversal.next(),Some(Scheduled::Target(row)) if u32::from(row)==1));
    assert_eq!(traversal.state(20.into()), Some(reached));
    assert_eq!(traversal.reach(1.into(), 20.into(), bottom, reached), None);
    assert!(traversal.next().is_none());
    traversal.start(0.into(), 10.into(), bottom);
    assert_eq!(traversal.state(20.into()), None);
    assert_eq!(
        traversal.reach(1.into(), 20.into(), bottom, reached),
        Some(reached)
    );
}
#[test]
fn schedules_increasing_states_and_deduplicates_transitions() {
    check(&mut Traversal::default());
}
