//! Check `resolves` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::ResolvesExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::Resolves;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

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
            expected: relations::named("resolves"),
        },
        expect: Expect::Value(4),
    },
    Case {
        name: CaseName("literal_expression_resolves_no_names"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "false;")],
            expected: reading::expected_rows::<ResolvesExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::resolves::item::",
        stringify!(ResolvesItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<Resolves>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    contract::check_projection::<Resolves>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::resolutions::service::ResolutionsService.resolves_rows"
        ),
    );
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
