//! Check `defines` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Defines;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("defines_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "defines",
                include_str!("../../../../../../tests/fixtures/relations/defines/input.rs"),
            )
        },
        expect: Expect::Value(40),
    },
    Case {
        name: CaseName("comment_only_file_has_no_defines_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<Defines>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::defines::item::",
            stringify!(DefinesItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
