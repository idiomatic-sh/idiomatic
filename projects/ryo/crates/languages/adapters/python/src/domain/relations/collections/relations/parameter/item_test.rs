//! Check `parameter` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::Parameter;

include!("../../../../../../tests/fixtures/relations/parameter/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("parameter_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!("../../../../../../tests/fixtures/relations/parameter/input.py"),
                )],
                expected(),
            )
        },
        expect: Expect::Value(13),
    },
    Case {
        name: CaseName("empty_parameter_list"),
        word: Word::Succeeds,
        input: || Source::Sample("def f(): pass", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let reader = probe();
    check(|path, text| reader.reading::<Parameter>(path, text), source)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
