//! Check `visibility` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::VisibilityExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::Visibility;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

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
            expected: reading::expected_rows::<VisibilityExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::visibility::item::",
        stringify!(VisibilityItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Visibility>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    contract::check_projection::<Visibility>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::visibilities::service::VisibilitiesService.visibility_rows"
        ),
    );
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
