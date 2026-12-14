//! Check `scope` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Scope;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("scope_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "scope",
                include_str!("../../../../../../tests/fixtures/relations/scope/input.rs"),
            )
        },
        expect: Expect::Value(12),
    },
    Case {
        name: CaseName("comment_only_file_retains_its_module_scope"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(1),
    },
];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(check::<Scope>(source)));
}
