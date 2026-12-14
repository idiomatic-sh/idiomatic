//! Check `entry` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::read_at;
use ryo_language::{Entry, RelationsItem as _};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("entry_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "entry/input.json",
                include_bytes!("../../../../../../tests/fixtures/relations/entry/input.json"),
            )
        },
        expect: Expect::Value(11),
    },
    Case {
        name: CaseName("empty_object_has_no_members"),
        word: Word::Succeeds,
        input: || Source::sample(b"{}", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    check_with(source, Entry::kinds(), read_at::<Entry>)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
