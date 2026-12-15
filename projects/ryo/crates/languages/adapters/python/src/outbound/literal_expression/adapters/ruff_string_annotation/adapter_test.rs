//! The parser accepts string annotations and declines other carriers.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::literal_expression_parsing::types::{
    CarrierInput, LiteralDialect, LiteralParseOutcome,
};
use crate::fixtures::contract::QuietKit;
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
    let adapter = super::factory::new(QuietKit);
    crate::outbound::literal_expression::fixtures::contract::check(&adapter);
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(adapter.parse(CarrierInput(source), LiteralDialect::PythonStringAnnotation))
    });
}
