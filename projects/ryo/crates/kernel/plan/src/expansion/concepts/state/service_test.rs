//! Unit tests for expansion state helpers and hash-consed step appending.

use crate::expansion::concepts::state::service::{col_num, hash_call, lookup_step};
use crate::expansion::concepts::state::types::{ProgramScope, ShapeSlot, StepBinding};
use crate::lower::types::PlanLoweringError;
use ryo_operators::{OperatorCall, RelationInput, StepNumber};
use ryo_table::ColumnNumber;

#[test]
fn state_helpers_hash_calls_and_resolve_scope_steps() {
    let mut scope = ProgramScope::default();
    let _prev = scope
        .steps
        .insert(StepBinding("nodes"), StepNumber::from(3_usize));
    assert_eq!(
        lookup_step(&scope, StepBinding("nodes")),
        Ok(StepNumber::from(3_usize))
    );
    assert!(matches!(
        lookup_step(&scope, StepBinding("missing")),
        Err(PlanLoweringError::UnknownStep(_))
    ));
    assert_eq!(col_num(ShapeSlot(2)), ColumnNumber::from(2_u32));
    let hasher = hashbrown::DefaultHashBuilder::default();
    let call = OperatorCall::Base(RelationInput::from(0_u32));
    assert_eq!(hash_call(&hasher, &call), hash_call(&hasher, &call));
}
