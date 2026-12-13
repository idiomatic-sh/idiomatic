//! Unit tests for the `numeric_literals` domain service.

use super::interface::NumericLiterals as _;
use super::service::NumericLiteralsService;
use super::types::NumberValue;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::syntax::types::LexemeText;

/// Scenarios exercising `NumericLiteralsService::decoded`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Decodes a hexadecimal integer literal with suffix.
    HexWithSuffix(&'static str),
    /// Decodes a decimal float literal with underscores.
    Float(&'static str),
}

/// Case table for `numeric_literals`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("decodes_hex_integer_with_suffix"),
        word: Word::Succeeds,
        input: || Scenario::HexWithSuffix("0xff_u16"),
        expect: Expect::Value("int:255:u16"),
    },
    Case {
        name: CaseName("decodes_decimal_float_literal"),
        word: Word::Succeeds,
        input: || Scenario::Float("1_0.5f64"),
        expect: Expect::Value("float:f64"),
    },
];

/// Runs one `numeric_literals` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    let text = match scenario {
        Scenario::HexWithSuffix(raw) | Scenario::Float(raw) => raw,
    };
    let Some(decoded) =
        NumericLiteralsService::new(crate::fixtures::contract::QuietKit).decoded(LexemeText(text))
    else {
        return "none";
    };
    let suffix = decoded.suffix.map_or("", <&str>::from);
    let rendered = match decoded.value {
        NumberValue::Integer(val) => format!("int:{}:{suffix}", val.0),
        NumberValue::Float(_) => format!("float:{suffix}"),
    };
    Box::leak(rendered.into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
