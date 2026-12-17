//! Check `static_import` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::StaticImportExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::StaticImport;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("static_import_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/static_import/input.ts"),
            )],
            expected: relations::named("static_import"),
        },
        expect: Expect::Value(5),
    },
    Case {
        name: CaseName("local_binding_does_not_import"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "const value = true;")],
            expected: reading::expected_rows::<StaticImportExpectedRow>(&[]),
        },
        expect: Expect::Value(0),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::static_import::item::",
        stringify!(StaticImportItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<StaticImport>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    contract::check_projection::<StaticImport>(
        CASES,
        concat!(
            env!("CARGO_CRATE_NAME"),
            "::domain::imports::service::ImportsService.static_import_rows"
        ),
    );
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
