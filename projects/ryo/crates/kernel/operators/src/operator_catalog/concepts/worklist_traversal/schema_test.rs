//! Verify worklist frontier updates and transition emission.
use super::schema::Traversal;
#[test]
fn schedules_increasing_states_and_emits_transition_row() {
    crate::operator_catalog::collections::operators::worklist::item_test::check_traversal(
        &mut Traversal::default(),
    );
}
