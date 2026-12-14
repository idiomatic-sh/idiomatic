//! Check `assigns` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{AssignsExpectedRow, expected_rows};
use crate::fixtures::contracts::probe;
use crate::fixtures::relations;
use ryo_language::{Assigns, FactAnswer, FillExtent};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("assigns_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/assigns/input.ts"),
            )],
            expected: relations::named("assigns"),
        },
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("bare_declaration_does_not_assign"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "let pending;")],
            expected: expected_rows::<AssignsExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::assigns::item::",
        stringify!(AssignsItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Assigns>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
