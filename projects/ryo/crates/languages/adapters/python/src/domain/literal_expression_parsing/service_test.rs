//! The `literal_expression_parsing` service's cases: the name of each outcome.

use super::interface::LiteralExpressionParsing as _;

use super::types::LiteralParseOutcome;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// Nothing is given.
type Input = ();
/// The name of every outcome, joined by `|`.
type Value = &'static str;
/// Nothing is refused.
type Failure = ();

/// The rows of this concept's cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("each_outcome_has_its_name"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("parsed|malformed|unavailable"),
}];

fn subject((): Input) -> &'static str {
    let names: Vec<&str> = [
        LiteralParseOutcome::Parsed,
        LiteralParseOutcome::Malformed,
        LiteralParseOutcome::Unavailable,
    ]
    .into_iter()
    .map(|each| {
        <&str>::from(
            crate::composition::literal_expression_parsing(
                crate::model_names(&crate::fixtures::contract::QuietKit),
                crate::fixtures::contract::QuietKit,
            )
            .outcome_name(each),
        )
    })
    .collect();
    Box::leak(names.join("|").into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
