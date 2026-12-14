//! Check `visibility` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Visibility;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("visibility_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "visibility",
                include_str!("../../../../../../tests/fixtures/relations/visibility/input.rs"),
            )
        },
        expect: Expect::Value(15),
    },
    Case {
        name: CaseName("comment_only_file_has_no_visibility_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<Visibility>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::visibility::item::",
            stringify!(VisibilityItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
