//! Unit tests for expansion state helpers and hash-consed step appending.

use crate::expansion::concepts::state::service::{col_num, hash_call, lookup_step};
use crate::expansion::concepts::state::types::{ProgramScope, ShapeSlot, StepBinding};
use crate::lower::types::PlanLoweringError;
use ryo_operators::{OperatorCall, RelationInput, StepNumber};
use ryo_table::table::schema::ColumnNumber;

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

#[test]
fn prepare_rule_scope_refuses_a_missing_parameter_before_executing_statements() {
    use crate::cases::{TestEventLog, count_enters, count_leaves, single_pack};
    use crate::expansion::concepts::state::service::RuleScopes;
    use crate::expansion::types::ExpandedFailure;
    use ryo_ryoql::RuleProgram;
    use ryo_ryoql::parse::service::program as shared_program;
    let pack = single_pack(
        "r0",
        "param wanted: string; let n = select id, file, span from \"syntax-tree\" where kind = $wanted; emit n subject file key(span);",
    );
    let rule = &pack.rules[0];
    let RuleProgram::Parsed(parsed) = &rule.program else {
        panic!("expected parsed root")
    };
    let log = TestEventLog::default();
    let scopes = RuleScopes::new(log.clone());
    let point = "ryo_plan::expansion::concepts::state::service::prepare_rule_scope";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert!(
        matches!(scopes.prepare_rule_scope(rule,shared_program(parsed)),Err(ExpandedFailure::Lowering(PlanLoweringError::NotGiven(name))) if name.as_ref()=="wanted")
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}
