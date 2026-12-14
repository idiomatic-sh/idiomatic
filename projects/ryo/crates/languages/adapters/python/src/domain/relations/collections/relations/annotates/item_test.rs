//! Check `annotates` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::Annotates;

include!("../../../../../../tests/fixtures/relations/annotates/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("annotates_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!("../../../../../../tests/fixtures/relations/annotates/input.py"),
                )],
                expected(),
            )
        },
        expect: Expect::Value(9),
    },
    Case {
        name: CaseName("unannotated_parameter"),
        word: Word::Succeeds,
        input: || Source::Sample("def f(x): pass", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let reader = probe();
    check(|path, text| reader.reading::<Annotates>(path, text), source)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
