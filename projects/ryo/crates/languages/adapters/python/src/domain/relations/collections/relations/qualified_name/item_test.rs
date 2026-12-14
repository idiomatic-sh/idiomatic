//! Check `qualified_name` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::QualifiedName;

include!("../../../../../../tests/fixtures/relations/qualified_name/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("qualified_name_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/qualified_name/input.py"
                    ),
                )],
                expected(),
            )
        },
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("no_names"),
        word: Word::Succeeds,
        input: || Source::Sample("pass", Vec::new()),
        expect: Expect::Value(0),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let reader = probe();
    check(
        |path, text| reader.reading::<QualifiedName>(path, text),
        source,
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
