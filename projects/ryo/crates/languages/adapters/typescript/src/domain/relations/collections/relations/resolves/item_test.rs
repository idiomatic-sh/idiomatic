//! Check `resolves` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::{FactAnswer, FillExtent, Resolves};

include!("../../../../../../tests/fixtures/relations/resolves/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("resolves_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/resolves/input.ts"),
            )],
            expected: expected(),
        },
        expect: Expect::Value(4),
    },
    Case {
        name: CaseName("literal_expression_resolves_no_names"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "false;")],
            expected: expected_rows::<ResolvesExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let reader = probe();
    check(source, |path, text| reader.reading::<Resolves>(path, text))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
