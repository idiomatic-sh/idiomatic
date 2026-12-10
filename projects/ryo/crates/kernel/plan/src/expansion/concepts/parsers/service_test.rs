//! Unit tests for structured operator argument parsers during expansion.

use crate::expansion::concepts::parsers::service::{take_bound, take_direction};
use crate::expansion::concepts::state::types::{
    ArgKey, GivenArgs, LoweredArg, LoweredArgValue, OperatorSpelling,
};
use ryo_operators::{AsOfBound, Direction, LiteralText, PlanConstant};

#[test]
fn parsers_decode_axis_direction_and_bound() {
    let mut args = GivenArgs {
        operator: OperatorSpelling("as-of"),
        arguments: vec![
            LoweredArg {
                name: ArgKey(String::from("direction")),
                value: LoweredArgValue::Constant(PlanConstant::Text(LiteralText::from(
                    String::from("ancestor"),
                ))),
            },
            LoweredArg {
                name: ArgKey(String::from("bound")),
                value: LoweredArgValue::Constant(PlanConstant::Text(LiteralText::from(
                    String::from("at-or-before"),
                ))),
            },
        ],
        written_inputs: Vec::new(),
    };
    assert_eq!(
        take_direction(&mut args).expect("direction"),
        Direction::Ancestor
    );
    assert_eq!(take_bound(&mut args).expect("bound"), AsOfBound::AtOrBefore);
}
