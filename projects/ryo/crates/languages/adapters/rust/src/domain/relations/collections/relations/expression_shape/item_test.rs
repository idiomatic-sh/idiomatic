//! Check `expression_shape` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::ExpressionShape;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("expression_shape_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "expression_shape",
                include_str!(
                    "../../../../../../tests/fixtures/relations/expression_shape/input.rs"
                ),
            )
        },
        expect: Expect::Value(34),
    },
    Case {
        name: CaseName("comment_only_file_has_no_expression_shape_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<ExpressionShape>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::expression_shape::item::",
            stringify!(ExpressionShapeItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
