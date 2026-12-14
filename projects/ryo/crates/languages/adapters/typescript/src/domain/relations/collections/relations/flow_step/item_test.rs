//! Check `flow_step` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use ryo_language::{FactAnswer, FillExtent, FlowStep};

include!("../../../../../../tests/fixtures/relations/flow_step/expected.rs");

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("flow_step_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/flow_step/input.ts"),
            )],
            expected: expected(),
        },
        expect: Expect::Value(24),
    },
    Case {
        name: CaseName("comment_does_not_execute_a_step"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "// empty")],
            expected: expected_rows::<FlowStepExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let reader = probe();
    check(source, |path, text| reader.reading::<FlowStep>(path, text))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
