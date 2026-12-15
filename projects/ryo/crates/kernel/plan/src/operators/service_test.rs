//! Unit tests for relational, graph, and grouping operator call builders.
use crate::arguments::types::{ArgKey, LoweredArg, LoweredArgValue, OperatorSpelling};
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::lower::types::{PlanLoweringError, WrittenText};
use crate::operators::interface::OperatorsServicePort;
use ryo_operators::{OperatorCall, OperatorLookup, OperatorName, StepNumber, UnionArguments};

#[test]
fn build_operator_call_builds_union_and_refuses_unknown_operator() {
    let log = TestEventLog::default();
    let arguments = crate::factory::new(log.clone()).arguments();
    let parsers = crate::factory::new((arguments.clone(), log.clone())).parsers();
    let text = crate::factory::new((arguments.clone(), parsers.clone(), log.clone())).text_ops();
    check(
        &super::factory::new(arguments, parsers, text, TestEventLog::clone(&log)),
        &log,
    );
}
fn check(owner: &impl OperatorsServicePort, log: &TestEventLog) {
    let point = "ryo_plan::expansion::concepts::operators::service::build_operator_call";
    assert_eq!(count_enters(&log.events(), point), 0);
    let expected = OperatorCall::Union(UnionArguments {
        left: 0_usize.into(),
        right: 1_usize.into(),
        extra: Vec::new(),
    });
    let request = vec![
        LoweredArg {
            name: ArgKey(String::from("left")),
            value: LoweredArgValue::Step(StepNumber::from(0_usize)),
        },
        LoweredArg {
            name: ArgKey(String::from("right")),
            value: LoweredArgValue::Step(StepNumber::from(1_usize)),
        },
    ];
    let inputs = vec![StepNumber::from(0_usize), StepNumber::from(1_usize)];
    assert_eq!(
        owner.build_operator_call(
            OperatorLookup::Named(OperatorName::Union),
            OperatorSpelling("union"),
            request,
            inputs
        ),
        Ok(expected)
    );
    let missing = PlanLoweringError::OperatorArgument {
        operator: WrittenText::from(String::from("bogus")),
        argument: WrittenText::from(String::from("bogus")),
    };
    assert_eq!(
        owner.build_operator_call(
            OperatorLookup::Unknown,
            OperatorSpelling("bogus"),
            Vec::new(),
            Vec::new()
        ),
        Err(missing)
    );
    assert_eq!(count_enters(&log.events(), point), 2);
    assert_eq!(count_leaves(&log.events(), point), 2);
}

#[test]
fn project_requires_a_list_of_column_names() {
    let log = TestEventLog::default();
    let owner = crate::lower_fixture::operator_calls(
        crate::factory::new(log.clone()).arguments(),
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
