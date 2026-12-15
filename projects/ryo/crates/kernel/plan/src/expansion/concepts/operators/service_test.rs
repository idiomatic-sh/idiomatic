//! Unit tests for relational, graph, and grouping operator call builders.

use crate::BuildOperatorCall as _;
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::concepts::state::types::{
    ArgKey, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use crate::lower::types::PlanLoweringError;
use ryo_operators::{OperatorCall, OperatorLookup, OperatorName, StepNumber};

#[test]
fn build_operator_call_builds_union_and_refuses_unknown_operator() {
    let point = "ryo_plan::expansion::concepts::operators::service::build_operator_call";
    let log = TestEventLog::default();
    let owner = crate::lower::service_test::lower_fixture::operator_calls(
        crate::ArgumentsService::new(log.clone()),
        log.clone(),
    );
    assert_eq!(count_enters(&log.events(), point), 0);
    let call = owner
        .build_operator_call(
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
        owner.build_operator_call(OperatorLookup::Unknown,OperatorSpelling("bogus"),Vec::new(),Vec::new()),
        Err(PlanLoweringError::OperatorArgument {operator,argument}) if operator.as_ref()=="bogus" && argument.as_ref()=="bogus"
    ));

    assert_eq!(count_enters(&log.events(), point), 2);
    assert_eq!(count_leaves(&log.events(), point), 2);
}

#[test]
fn project_requires_a_list_of_column_names() {
    let log = TestEventLog::default();
    let owner = crate::lower::service_test::lower_fixture::operator_calls(
        crate::ArgumentsService::new(log.clone()),
        log.clone(),
    );
    let args = vec![LoweredArg {
        name: ArgKey("from".to_owned()),
        value: LoweredArgValue::Step(StepNumber::from(2_usize)),
    }];
    assert!(
        matches!(owner.build_operator_call(OperatorLookup::Named(OperatorName::Project),OperatorSpelling("project"),args,Vec::new()),Err(PlanLoweringError::OperatorArgument{operator,argument}) if operator.as_ref()=="project" && argument.as_ref()=="columns")
    );
    let point = "ryo_plan::expansion::concepts::operators::service::build_operator_call";
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}
