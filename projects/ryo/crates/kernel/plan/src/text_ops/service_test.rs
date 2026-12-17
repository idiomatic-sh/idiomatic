//! Unit tests for span, text, render, prefix, and subtree-class operator builders.

use crate::arguments::types::{ArgKey, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling};
use crate::cases::{TestEventLog, count_enters, count_leaves};
use crate::lower::errors::PlanLoweringError;
use crate::lower::errors::WrittenText;
use crate::text_ops::interface::TextOpsServicePort;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::SpanBoundsArguments;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::types::ColumnName;

#[test]
fn build_text_and_tree_call_lowers_span_bounds() {
    let log = TestEventLog::default();
    let arguments = ryo_plan::arguments::factory::new(log.clone());
    let parsers = ryo_plan::parsers::factory::new(arguments.clone(), log.clone());
    check(
        &super::factory::new(arguments, parsers, TestEventLog::clone(&log)),
        &log,
    );
}
fn check(owner: &impl TextOpsServicePort, log: &TestEventLog) {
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
    let point = "ryo_plan::expansion::concepts::text_ops::service::build_text_and_tree_call";
    assert_eq!(count_enters(&log.events(), point), 0);
    let expected = OperatorCall::SpanBounds(SpanBoundsArguments {
        from: 0_usize.into(),
        span: ColumnName::from(String::from("span")),
        start_output: ColumnName::from(String::from("start")),
        end_output: ColumnName::from(String::from("end")),
    });
    assert_eq!(
        owner.build_text_and_tree_call(&mut args, OperatorName::SpanBounds),
        Ok(expected)
    );
    assert_eq!(count_enters(&log.events(), point), 1);
    assert_eq!(count_leaves(&log.events(), point), 1);
    let missing = PlanLoweringError::OperatorArgument {
        operator: WrittenText::from(String::from("span-bounds")),
        argument: WrittenText::from(String::from("from")),
    };
    assert_eq!(
        owner.build_text_and_tree_call(&mut args, OperatorName::SpanBounds),
        Err(missing)
    );
    assert_eq!(count_enters(&log.events(), point), 2);
    assert_eq!(count_leaves(&log.events(), point), 2);
}
