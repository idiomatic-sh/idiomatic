//! Check `decorates` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{DecoratesExpectedRow, expected_rows};
use crate::fixtures::relations;
use ryo_language::{Decorates, FactAnswer, FillExtent};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("decorates_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/decorates/input.ts"),
            )],
            expected: relations::named("decorates"),
        },
        expect: Expect::Value(10),
    },
    Case {
        name: CaseName("class_without_decorators"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "class Plain {}")],
            expected: expected_rows::<DecoratesExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::decorates::item::",
        stringify!(DecoratesItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Decorates>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    super::super::fixtures::contract::check_projection::<Decorates>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::decorations::service::DecorationsService.decorates_rows"
        ),
    );
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
