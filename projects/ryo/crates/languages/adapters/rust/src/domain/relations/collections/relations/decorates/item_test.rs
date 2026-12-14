//! Check `decorates` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Decorates;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("decorates_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "decorates",
                include_str!("../../../../../../tests/fixtures/relations/decorates/input.rs"),
            )
        },
        expect: Expect::Value(6),
    },
    Case {
        name: CaseName("comment_only_file_has_no_decorates_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<Decorates>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::decorates::item::",
            stringify!(DecoratesItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
