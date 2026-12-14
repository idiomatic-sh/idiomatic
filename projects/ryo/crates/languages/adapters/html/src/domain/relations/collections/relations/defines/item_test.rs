//! Check `defines` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::read_at;
use ryo_language::{Defines, RelationsItem as _};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("defines_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "defines/input.html",
                include_bytes!("../../../../../../tests/fixtures/relations/defines/input.html"),
            )
        },
        expect: Expect::Value(3),
    },
    Case {
        name: CaseName("paragraph_without_an_id_has_no_definition"),
        word: Word::Succeeds,
        input: || Source::sample(b"<p>text</p>", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    check_with(source, Defines::kinds(), read_at::<Defines>)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
