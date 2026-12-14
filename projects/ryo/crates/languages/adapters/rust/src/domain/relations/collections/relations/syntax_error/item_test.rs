//! Check `syntax_error` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::SyntaxError;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("syntax_error_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "syntax_error",
                include_str!("../../../../../../tests/fixtures/relations/syntax_error/input.rs"),
            )
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("comment_only_file_has_no_syntax_error_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<SyntaxError>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::syntax_error::item::",
            stringify!(SyntaxErrorItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
