//! Unit tests for relational, graph, and grouping operator call builders.

use crate::expansion::concepts::operators::service::{build_operator_call, unknown_operator};
use crate::expansion::concepts::state::types::{
    ArgKey, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use crate::lower::types::PlanLoweringError;
use ryo_operators::{OperatorCall, OperatorLookup, OperatorName, StepNumber};

#[test]
fn build_operator_call_builds_union_and_refuses_unknown_operator() {
    let call = build_operator_call(
        OperatorLookup::Named(OperatorName::Union),
        OperatorSpelling("union"),
        vec![
            LoweredArg {
                name: ArgKey(String::from("left")),
                value: LoweredArgValue::Step(StepNumber::from(0_usize)),
            },
            LoweredArg {
                name: ArgKey(String::from("right")),
                value: LoweredArgValue::Step(StepNumber::from(1_usize)),
            },
        ],
        vec![StepNumber::from(0_usize), StepNumber::from(1_usize)],
    )
    .expect("union call");
    assert!(matches!(call, OperatorCall::Union(_)));
    assert!(matches!(
        unknown_operator(OperatorSpelling("bogus")),
        PlanLoweringError::OperatorArgument { .. }
    ));
}
