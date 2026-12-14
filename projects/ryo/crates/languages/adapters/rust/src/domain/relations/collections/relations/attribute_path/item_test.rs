//! Check `attribute_path` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::AttributePath;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("attribute_path_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "attribute_path",
                include_str!("../../../../../../tests/fixtures/relations/attribute_path/input.rs"),
            )
        },
        expect: Expect::Value(7),
    },
    Case {
        name: CaseName("comment_only_file_has_no_attribute_path_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<AttributePath>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::attribute_path::item::",
            stringify!(AttributePathItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
