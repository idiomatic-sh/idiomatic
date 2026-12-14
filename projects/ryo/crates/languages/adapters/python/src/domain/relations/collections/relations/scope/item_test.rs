//! Check `scope` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::Scope;

include!("../../../../../../tests/fixtures/relations/scope/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("scope_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!("../../../../../../tests/fixtures/relations/scope/input.py"),
                )],
                expected(),
            )
        },
        expect: Expect::Value(10),
    },
    Case {
        name: CaseName("module_encloses_itself"),
        word: Word::Succeeds,
        input: || {
            Source::Sample(
                "pass\n",
                expected_rows(&[ScopeExpectedRow {
                    file: file("item.py"),
                    parent: node(0),
                    child: node(0),
                    span: span((1, 1), (2, 1)),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let reader = probe();
    check(|path, text| reader.reading::<Scope>(path, text), source)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
