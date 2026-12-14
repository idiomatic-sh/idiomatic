//! Check `identifier` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::Identifier;

include!("../../../../../../tests/fixtures/relations/identifier/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("identifier_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!("../../../../../../tests/fixtures/relations/identifier/input.py"),
                )],
                expected(),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("name_inside_comment"),
        word: Word::Succeeds,
        input: || Source::Sample("# name", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let reader = probe();
    check(
        |path, text| reader.reading::<Identifier>(path, text),
        source,
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
