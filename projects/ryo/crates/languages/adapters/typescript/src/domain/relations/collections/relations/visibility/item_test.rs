//! Check `visibility` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{VisibilityExpectedRow, expected_rows};
use crate::fixtures::relations;
use ryo_language::{FactAnswer, FillExtent, Visibility};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("visibility_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/visibility/input.ts"),
            )],
            expected: relations::named("visibility"),
        },
        expect: Expect::Value(10),
    },
    Case {
        name: CaseName("class_without_modifiers_has_no_visibility_token"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "class Box {}")],
            expected: expected_rows::<VisibilityExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::visibility::item::",
        stringify!(VisibilityItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Visibility>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    super::super::fixtures::contract::check_projection::<Visibility>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::visibilities::service::VisibilitiesService.visibility_rows"
        ),
    );
    run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
