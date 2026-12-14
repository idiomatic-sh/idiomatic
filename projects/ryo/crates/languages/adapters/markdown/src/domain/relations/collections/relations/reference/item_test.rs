//! Check `reference` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::read_at;
use ryo_language::{Reference, RelationsItem as _};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reference_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                ryo_language::Relation::Reference,
                "reference/input.md",
                include_bytes!("../../../../../../tests/fixtures/relations/reference/input.md"),
            )
        },
        expect: Expect::Value(7),
    },
    Case {
        name: CaseName("plain_text_does_not_link"),
        word: Word::Succeeds,
        input: || Source::sample(b"hello", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    check_with(source, Reference::kinds(), read_at::<Reference>)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
