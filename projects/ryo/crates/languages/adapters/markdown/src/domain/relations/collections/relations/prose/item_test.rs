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
                ryo_language::Relation::Prose,
                "prose/input.md",
                include_bytes!("../../../../../../tests/fixtures/relations/prose/input.md"),
            )
        },
        expect: Expect::Value(11),
    },
    Case {
        name: CaseName("empty_document_has_no_prose"),
        word: Word::Succeeds,
        input: || Source::sample(b"", Vec::new()),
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
