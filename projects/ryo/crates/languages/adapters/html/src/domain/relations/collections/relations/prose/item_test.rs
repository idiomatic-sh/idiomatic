//! Check `prose` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::read_at;
use ryo_language::{Prose, RelationsItem as _};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("prose_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "prose/input.html",
                include_bytes!("../../../../../../tests/fixtures/relations/prose/input.html"),
            )
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("a_comment_is_not_prose"),
        word: Word::Succeeds,
        input: || Source::sample(b"<!-- note -->", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    check_with(source, Prose::kinds(), read_at::<Prose>)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
