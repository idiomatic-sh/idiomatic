//! Check `assigns` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Assigns;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("assigns_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "assigns",
                include_str!("../../../../../../tests/fixtures/relations/assigns/input.rs"),
            )
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("comment_only_file_has_no_assigns_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<Assigns>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::assigns::item::",
            stringify!(AssignsItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
