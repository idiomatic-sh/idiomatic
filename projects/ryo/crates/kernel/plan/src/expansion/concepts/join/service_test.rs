//! Unit tests for lowering `join(...)` sugar calls into two-source `Select` steps.

use crate::cases::{TestEventLog, check_query, count_enters, count_leaves};
use crate::expansion::concepts::join::service::JoinSelects;
use crate::expansion::concepts::state::types::{OperatorSpelling, ProgramScope};
use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::calls;
use crate::lower::service_test::lower_fixture::single_pack;
use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService, StepNumber};
use ryo_relations::CatalogService;
use ryo_ryoql::Expression;

#[test]
fn lower_join_call_lowers_two_relation_inputs_into_select() {
    let source = "let j = join(left=\"syntax-tree\", right=\"comment\", left-on=[\"file\"], right-on=[\"file\"], output={id: [\"left\", \"id\"], file: [\"left\", \"file\"], span: [\"left\", \"span\"]});\n\
                  emit j subject \"file\" key(\"span\");";
    let checked = check_query(source);
    let Expression::Call(call) = &checked.linked.steps[0].expression else {
        panic!("expected join call");
    };
    let log = TestEventLog::default();
    let owner = JoinSelects::new(log.clone());
    let point = "ryo_plan::expansion::concepts::join::service::lower_join_select";
    assert_eq!(count_enters(&log.events(), point), 0);
    let direct = owner
        .lower_join_select(
            OperatorSpelling("join"),
            StepNumber::from(0_usize),
            StepNumber::from(1_usize),
            &call.arguments,
            &ProgramScope::default(),
        )
        .expect("direct join select");
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    assert!(matches!(
        direct,
        OperatorCall::Select(select) if select.sources.len() == 2
    ));

    let pack = single_pack("join-rule", source);
    let ops = OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
    let expanded = crate::lower::service_test::lower_fixture::expansion(CatalogService, ops, Off)
        .expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    assert!(expanded.unplanned.is_empty(), "{:?}", expanded.unplanned);
    assert!(calls(&expanded.steps).iter().any(|step_call| matches!(
        step_call,
        OperatorCall::Select(select) if select.sources.len() == 2
    )));
}

#[test]
fn join_refuses_missing_keys_and_unequal_key_counts() {
    use crate::expansion::types::ExpandedFailure;
    use crate::lower::types::PlanLoweringError;
    use ryo_ryoql::RuleProgram;
    let pack = single_pack(
        "r0",
        r#"let pair=join(left="syntax-tree", right="comment", left-on=["file"], right-on=["file","id"], output={span:["right","span"]}); emit pair subject span key(span);"#,
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("expected parsed root")
    };
    let Expression::Call(call) = &parsed.as_ref().steps[0].expression else {
        panic!("expected join call")
    };
    let log = TestEventLog::default();
    let owner = JoinSelects::new(log.clone());
    let lower = |args: &[ryo_ryoql::Argument]| {
        owner.lower_join_select(
            OperatorSpelling("join"),
            StepNumber::from(0_usize),
            StepNumber::from(1_usize),
            args,
            &ProgramScope::default(),
        )
    };
    assert!(
        matches!(lower(&[]),Err(ExpandedFailure::Lowering(PlanLoweringError::NotGiven(name))) if name.as_ref()=="left-on")
    );
    assert!(
        matches!(lower(&call.arguments),Err(ExpandedFailure::Lowering(PlanLoweringError::OperatorArgument{argument,..})) if argument.as_ref()=="right-on")
    );
    let point = "ryo_plan::expansion::concepts::join::service::lower_join_select";
    assert_eq!(count_enters(&log.events(), point), 2);
    assert_eq!(count_leaves(&log.events(), point), 2);
}
