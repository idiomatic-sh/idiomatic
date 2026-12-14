//! Check `static_import` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::StaticImport;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("static_import_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "static_import",
                include_str!("../../../../../../tests/fixtures/relations/static_import/input.rs"),
            )
        },
        expect: Expect::Value(4),
    },
    Case {
        name: CaseName("comment_only_file_has_no_static_import_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<StaticImport>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::static_import::item::",
            stringify!(StaticImportItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
