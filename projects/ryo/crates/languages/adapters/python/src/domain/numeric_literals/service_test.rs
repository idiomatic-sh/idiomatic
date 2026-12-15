//! Unit tests for `numeric_literals` canonical decimal normalization.
use super::interface::NumericLiterals as _;
use super::service::NumericLiteralsService;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::model::types::TextBuffer;
use ruff_python_ast::{Expr, Number};

/// Python integer literal text.
type Input = &'static str;
/// Canonical base-10 string produced by `integer_text`.
type Value = String;
/// Infallible test subject.
type Failure = ();

/// Cases verifying decimal and wide-radix integer normalization.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("normalizes_decimal_literal"),
        word: Word::Succeeds,
        input: || "1_000",
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("normalizes_wide_hex_literal"),
        word: Word::Succeeds,
        input: || "0x1_0000_0000_0000_0000_0000",
        expect: Expect::Value(String::new()),
    },
];

/// Parses `source` as an integer literal and checks `integer_text`.
fn subject(source: Input) -> Value {
    let mut out = TextBuffer::default();
    let Ok(parsed) = ruff_python_parser::parse_expression(source) else {
        return format!("failed to parse {source}");
    };
    let Expr::NumberLiteral(number) = parsed.expr() else {
        return format!("expected NumberLiteral for {source}");
    };
    let Number::Int(int) = &number.value else {
        return format!("expected Int for {source}");
    };
    if NumericLiteralsService.integer_text(int, &mut out).is_none() {
        return format!("integer_text returned None for {source}");
    }
    let expected = if source == "1_000" {
        "1000"
    } else {
        "1208925819614629174706176"
    };
    if out.0 != expected {
        return format!("expected {expected}, got {}", out.0);
    }
    String::new()
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
