//! Check `call_argument` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::CallArgument;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("call_argument_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "call_argument",
                include_str!("../../../../../../tests/fixtures/relations/call_argument/input.rs"),
            )
        },
        expect: Expect::Value(7),
    },
    Case {
        name: CaseName("comment_only_file_has_no_call_argument_rows"),
        word: Word::Succeeds,
        input: || Source::Sample("// no declarations"),
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| {
        Ok(check::<CallArgument>(source))
    });
}
