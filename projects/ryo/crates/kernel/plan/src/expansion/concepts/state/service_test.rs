//! Unit tests for expansion state helpers and hash-consed step appending.
use super::interface::StateServicePort;
use super::types::{FragmentAlias, ModuleRef};
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::concepts::state::service::{col_num, hash_call, lookup_step};
use crate::expansion::concepts::state::types::{ProgramScope, ShapeSlot, StepBinding};
use crate::expansion::types::ExpandedFailure;
use crate::lower::types::PlanLoweringError;
use crate::lower::types::WrittenText;
use crate::lower_fixture;
use hashbrown::DefaultHashBuilder;
use instrumentation::Off;
use ryo_operators::{OperatorCall, RelationInput, StepNumber};
use ryo_ryoql::RuleProgram;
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
    let hasher = DefaultHashBuilder::default();
    let call = OperatorCall::Base(RelationInput::from(0_u32));
    assert_eq!(hash_call(&hasher, &call), hash_call(&hasher, &call));
}

#[test]
fn prepare_rule_scope_refuses_a_missing_parameter_before_executing_statements() {
    let pack = lower_fixture::single_pack(
        "r0",
        "param wanted: string; let n = select id, file, span from \"syntax-tree\" where kind = $wanted; emit n subject file key(span);",
    );
    let rule = &pack.rules[0];
    let RuleProgram::Parsed(parsed) = &rule.program else {
        panic!("expected parsed root")
    };
    let log = TestEventLog::default();
    let scopes = super::factory::new(log.clone());
    let point = "ryo_plan::expansion::concepts::state::service::prepare_rule_scope";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert!(
        matches!(scopes.prepare_rule_scope(rule,parsed.as_ref()),Err(ExpandedFailure::Lowering(PlanLoweringError::NotGiven(name))) if name.as_ref()=="wanted")
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}

#[test]
fn rule_scopes_resolve_imports_and_require_parameters() {
    check(&super::factory::new(Off));
}
fn check(service: &impl StateServicePort) {
    let pack = lower_fixture::single_pack(
        "imports",
        r#"import f from "frag"; let n = select id, file, span from "syntax-tree"; emit n subject file key(span);"#,
    );
    let rule = &pack.rules[0];
    let RuleProgram::Parsed(parsed) = &rule.program else {
        panic!("parsed imports")
    };
    let mut expected = ProgramScope::default();
    let _previous = expected
        .imports
        .insert(FragmentAlias("f"), ModuleRef("frag"));
    assert_eq!(
        service.prepare_rule_scope(rule, parsed.as_ref()),
        Ok(expected)
    );
    let missing = lower_fixture::single_pack(
        "requires",
        r#"param kind: string; let n = select id, file, span from "syntax-tree" where kind = $kind; emit n subject file key(span);"#,
    );
    let required = &missing.rules[0];
    let RuleProgram::Parsed(parameter_program) = &required.program else {
        panic!("parameter_program parameter")
    };
    let error = ExpandedFailure::Lowering(PlanLoweringError::NotGiven(WrittenText::from(
        String::from("kind"),
    )));
    assert_eq!(
        service.prepare_rule_scope(required, parameter_program.as_ref()),
        Err(error)
    );
}
