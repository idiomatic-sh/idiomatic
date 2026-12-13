//! Unit tests for primitive expansion call-argument consumers.

use crate::expansion::concepts::state::types::{
    ArgKey, ArgKeyRef, GivenArgPresence, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use crate::{ArgumentsService, ArgumentsServicePort as _, DeduplicationServicePort as _};
use ryo_operators::{LiteralText, PlanConstant, PlanNumber, StepNumber, WholeNumber};

#[test]
fn argument_consumers_extract_step_text_column_and_whole() {
    let owner = ArgumentsService::new(instrumentation::Off);
    let mut args = GivenArgs {
        operator: OperatorSpelling("test-op"),
        arguments: vec![
            LoweredArg {
                name: ArgKey(String::from("from")),
                value: LoweredArgValue::Step(StepNumber::from(1_usize)),
            },
            LoweredArg {
                name: ArgKey(String::from("col")),
                value: LoweredArgValue::Constant(PlanConstant::Text(LiteralText::from(
                    String::from("span"),
                ))),
            },
            LoweredArg {
                name: ArgKey(String::from("limit")),
                value: LoweredArgValue::Constant(PlanConstant::Number(PlanNumber::Whole(
                    WholeNumber::from(5_i64),
                ))),
            },
        ],
        written_inputs: vec![StepNumber::from(1_usize)],
    };
    assert_eq!(
        owner.has_arg(&args, ArgKeyRef("from")),
        GivenArgPresence::Present
    );
    assert_eq!(
        owner.take_step(&mut args, ArgKeyRef("from")).expect("step"),
        StepNumber::from(1_usize)
    );
    assert_eq!(
        owner
            .take_column(&mut args, ArgKeyRef("col"))
            .expect("col")
            .as_ref(),
        "span"
    );
    assert_eq!(
        i64::from(
            owner
                .take_whole(&mut args, ArgKeyRef("limit"))
                .expect("whole")
        ),
        5
    );
    let _missing = owner
        .take_text(&mut args, ArgKeyRef("absent"))
        .expect_err("absent arg");
}

#[test]
fn last_value_replaces_the_first_argument_without_changing_its_position() {
    use crate::cases::{TestEventLog, count_enters, count_leaves, single_pack};
    use ryo_ryoql::parse::service::program;
    use ryo_ryoql::{Expression, RuleProgram};
    let pack = single_pack(
        "r0",
        "let result = project(columns=[\"id\"], from=source, columns=[\"file\", \"span\"]); emit result subject file key(span);",
    );
    let RuleProgram::Parsed(parsed) = &pack.rules[0].program else {
        panic!("expected parsed root")
    };
    let Expression::Call(call) = &program(parsed).steps[0].expression else {
        panic!("expected projection")
    };
    let log = TestEventLog::default();
    let owner = ArgumentsService::new(log.clone());
    let point = "ryo_plan::expansion::concepts::arguments::service::deduplicate_args";
    assert_eq!(count_enters(&log.events(), point), 0);
    assert_eq!(
        owner.deduplicate_args(&call.arguments),
        vec![&call.arguments[2], &call.arguments[1]]
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
}
