//! Check `source_location` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::SourceLocationExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::SourceLocation;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("source_location_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[(
                "input.ts",
                include_str!("../../../../../../tests/fixtures/relations/source_location/input.ts"),
            )],
            expected: relations::named("source_location"),
        },
        expect: Expect::Value(13),
    },
    Case {
        name: CaseName("empty_file_has_a_zero_width_root"),
        word: Word::Succeeds,
        input: || Source {
            answer: FactAnswer::Answered(FillExtent::Asked),
            files: &[("boundary.ts", "")],
            expected: reading::expected_rows(&[SourceLocationExpectedRow {
                id: reading::node(0),
                file: reading::file("source_location/boundary.ts"),
                span: reading::span((1, 1), (1, 1)),
                start_line: reading::number(1),
                end_line: reading::number(1),
                start_byte: reading::number(0),
                end_byte: reading::number(0),
                start_column: reading::number(0),
                end_column: reading::number(0),
            }]),
        },
        expect: Expect::Value(1),
    },
];

/// Read this relation through the worker and verify its expected rows and coverage.
fn subject(source: &Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::source_location::item::",
        stringify!(SourceLocationItem),
        ".fill"
    ));
    let reader = contracts::probe(point.worker(), point.storage());
    contract::check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<SourceLocation>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(&source)));
}
