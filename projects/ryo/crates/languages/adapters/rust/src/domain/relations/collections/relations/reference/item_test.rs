//! Check `reference` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Reference;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reference_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "reference",
                include_str!("../../../../../../tests/fixtures/relations/reference/input.rs"),
            )
        },
        expect: Expect::Value(8),
    },
    Case {
        name: CaseName("comment_only_file_has_no_reference_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<Reference>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::reference::item::",
            stringify!(ReferenceItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
