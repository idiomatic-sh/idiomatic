//! Unit tests for span, text, render, prefix, and subtree-class operator builders.

use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::expansion::concepts::state::types::{
    ArgKey, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use crate::{ArgumentsService, ParsersService, TextOpsService, TextOpsServicePort as _};
use ryo_operators::{LiteralText, OperatorCall, OperatorName, PlanConstant, StepNumber};

#[test]
fn build_text_and_tree_call_lowers_span_bounds() {
    let mut args = GivenArgs {
        operator: OperatorSpelling("span-bounds"),
        arguments: vec![
            LoweredArg {
                name: ArgKey(String::from("from")),
                value: LoweredArgValue::Step(StepNumber::from(0_usize)),
            },
            LoweredArg {
                name: ArgKey(String::from("span")),
                value: LoweredArgValue::Constant(PlanConstant::Text(LiteralText::from(
                    String::from("span"),
                ))),
            },
            LoweredArg {
                name: ArgKey(String::from("start-output")),
                value: LoweredArgValue::Constant(PlanConstant::Text(LiteralText::from(
                    String::from("start"),
                ))),
            },
            LoweredArg {
                name: ArgKey(String::from("end-output")),
                value: LoweredArgValue::Constant(PlanConstant::Text(LiteralText::from(
                    String::from("end"),
                ))),
            },
        ],
        written_inputs: vec![StepNumber::from(0_usize)],
    };
    let log = TestEventLog::default();
    let arguments = ArgumentsService::new(log.clone());
    let parsers = ParsersService::new(arguments.clone(), log.clone());
    let owner = TextOpsService::new(arguments, parsers, log.clone());
    let point = "ryo_plan::expansion::concepts::text_ops::service::build_text_and_tree_call";
    assert_eq!(count_enters(&log.events(), point), 0);
    let built = owner
        .build_text_and_tree_call(&mut args, OperatorName::SpanBounds)
        .expect("valid span-bounds call");
    assert!(matches!(built, OperatorCall::SpanBounds(_)));
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    // The first call consumed every argument. The next must report the missing input.
    assert!(
        matches!(owner.build_text_and_tree_call(&mut args,OperatorName::SpanBounds),Err(crate::lower::types::PlanLoweringError::OperatorArgument{operator,argument}) if operator.as_ref()=="span-bounds" && argument.as_ref()=="from")
    );
    assert_eq!(count_enters(&log.events(), point), 2);
    assert_eq!(count_leaves(&log.events(), point), 2);
}
