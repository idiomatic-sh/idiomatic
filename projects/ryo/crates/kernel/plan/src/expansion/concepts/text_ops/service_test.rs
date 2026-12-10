//! Unit tests for span, text, render, prefix, and subtree-class operator builders.

use crate::expansion::concepts::state::types::{
    ArgKey, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use crate::expansion::concepts::text_ops::service::build_text_and_tree_call;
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
    let built = build_text_and_tree_call(&mut args, OperatorName::SpanBounds)
        .expect("valid span-bounds call");
    assert!(matches!(built, OperatorCall::SpanBounds(_)));
}
