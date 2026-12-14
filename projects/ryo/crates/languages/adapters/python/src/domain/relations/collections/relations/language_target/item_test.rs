//! Check `language_target` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::LanguageTarget;

include!("../../../../../../tests/fixtures/relations/language_target/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("language_target_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/language_target/input.py"
                    ),
                )],
                expected(),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("empty_module_uses_default_target"),
        word: Word::Succeeds,
        input: || {
            Source::Sample(
                "",
                expected_rows(&[LanguageTargetExpectedRow {
                    file: file("item.py"),
                    major: number(3),
                    minor: number(15),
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
    check(
        |path, text| reader.reading::<LanguageTarget>(path, text),
        source,
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
