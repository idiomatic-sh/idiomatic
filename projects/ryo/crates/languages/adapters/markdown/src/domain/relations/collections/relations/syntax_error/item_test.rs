//! Check `syntax_error` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::read_at;
use ryo_language::{RelationsItem as _, SyntaxError};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("syntax_error_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                ryo_language::Relation::SyntaxError,
                "syntax_error/input.md",
                include_bytes!("../../../../../../tests/fixtures/relations/syntax_error/input.md"),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("unicode_text_is_valid_markdown"),
        word: Word::Succeeds,
        input: || Source::sample("café".as_bytes(), Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    check_with(source, SyntaxError::kinds(), read_at::<SyntaxError>)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
