//! Verify worklist frontier updates in isolation.
use super::interface::WorklistTraversalServicePort;
use super::schema::{Scheduled, Traversal};
use crate::operator_catalog::concepts::worklist_lattice::schema::StateId;
use instrumentation::Off;

fn check(traversal: &mut impl WorklistTraversalServicePort) {
    let bottom = StateId(0);
    let reached = StateId(1);
    let origin = 10.into();
    let initial = Some(bottom);
    assert_ne!(traversal.state(origin), initial);
    traversal.start(0.into(), origin, bottom);
    assert_eq!(traversal.state(origin), initial);
    assert_eq!(traversal.next(), Some(Scheduled::Root(0.into())));
    assert_eq!(traversal.next(), None);
    assert_eq!(
        traversal.reach(1.into(), 20.into(), bottom, reached),
        Some(reached)
    );
    assert_eq!(traversal.next(), Some(Scheduled::Target(1.into())));
    assert_eq!(traversal.state(20.into()), Some(reached));
    assert_eq!(traversal.reach(1.into(), 20.into(), bottom, reached), None);
    assert_eq!(traversal.next(), None);
    traversal.start(0.into(), origin, bottom);
    assert_eq!(traversal.state(20.into()), None);
    assert_eq!(
        traversal.reach(1.into(), 20.into(), bottom, reached),
        Some(reached)
    );
}
#[test]
fn schedules_increasing_states_and_deduplicates_transitions() {
    check(&mut super::factory::new(&Off, &mut Traversal::default()));
}
