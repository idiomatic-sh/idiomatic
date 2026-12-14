//! Check `call_argument` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::{CallArgument, FactAnswer, FillExtent};

include!("../../../../../../tests/fixtures/relations/call_argument/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("call_argument_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/call_argument/input.ts"),
            )],
            expected: expected(),
        },
        expect: Expect::Value(7),
    },
    Case {
        name: CaseName("call_without_arguments"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "invoke();")],
            expected: expected_rows::<CallArgumentExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let reader = probe();
    check(source, |path, text| {
        reader.reading::<CallArgument>(path, text)
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
