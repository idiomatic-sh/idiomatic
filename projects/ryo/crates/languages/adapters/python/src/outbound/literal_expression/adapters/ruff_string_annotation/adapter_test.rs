//! The parser accepts string annotations and declines other carriers.
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralDialect, LiteralParseOutcome,
};
use crate::outbound::literal_expression::factory::ruff_string_annotation;
use crate::outbound::literal_expression::fixtures::contract::check;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort as _;

type Input = &'static str;
type Value = LiteralParseOutcome;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_unquoted_expression_is_not_a_string_carrier"),
        word: Word::Succeeds,
        input: || "list[int]",
        expect: Expect::Value(LiteralParseOutcome::Unavailable),
    },
    Case {
        name: CaseName("a_broken_string_is_unavailable"),
        word: Word::Succeeds,
        input: || "'unfinished",
        expect: Expect::Value(LiteralParseOutcome::Unavailable),
    },
];

#[test]
fn succeeds() {
    let adapter = ruff_string_annotation(crate::fixtures::contract::QuietKit);
    check(&adapter);
    run(CASES, Word::Succeeds, |source| {
        Ok(adapter.parse(CarrierInput(source), LiteralDialect::PythonStringAnnotation))
    });
}
