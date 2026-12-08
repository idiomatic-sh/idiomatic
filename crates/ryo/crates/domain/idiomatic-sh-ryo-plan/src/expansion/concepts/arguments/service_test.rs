//! Unit tests for primitive expansion call-argument consumers.

use crate::expansion::concepts::arguments::service::{
    has_arg, take_column, take_step, take_text, take_whole,
};
use crate::expansion::concepts::state::types::{
    ArgKey, ArgKeyRef, GivenArgPresence, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use ryo_operators::{LiteralText, PlanConstant, PlanNumber, StepNumber, WholeNumber};

#[test]
fn argument_consumers_extract_step_text_column_and_whole() {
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
    assert_eq!(has_arg(&args, ArgKeyRef("from")), GivenArgPresence::Present);
    assert_eq!(
        take_step(&mut args, ArgKeyRef("from")).expect("step"),
        StepNumber::from(1_usize)
    );
    assert_eq!(
        take_column(&mut args, ArgKeyRef("col"))
            .expect("col")
            .as_ref(),
        "span"
    );
    assert_eq!(
        i64::from(take_whole(&mut args, ArgKeyRef("limit")).expect("whole")),
        5
    );
    let _missing = take_text(&mut args, ArgKeyRef("absent")).expect_err("absent arg");
}
