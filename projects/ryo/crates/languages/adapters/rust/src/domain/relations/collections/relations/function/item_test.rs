//! Check `function` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Function;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("function_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "function",
                include_str!("../../../../../../tests/fixtures/relations/function/input.rs"),
            )
        },
        expect: Expect::Value(4),
    },
    Case {
        name: CaseName("comment_only_file_has_no_function_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

fn subject(source: Input) -> Value {
    check(
        source,
        crate::fixtures::reading::reading::<Function>,
        concat!(
            "ryo_rust::domain::relations::collections::relations::function::item::",
            stringify!(FunctionItem),
            ".fill"
        ),
    )
}

#[test]
fn succeeds() {
    let rows = crate::fixtures::reading::reading::<Function>(
        "item.rs",
        "fn f() {}",
        "ryo_rust::domain::relations::collections::relations::function::item::FunctionItem.fill",
    );
    assert_eq!(rows.len(), 1);
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
