//! Check `source_location` through the worker's production reader.

use super::super::fixtures::contract::{Source, check_with};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::{
    SourceLocationExpectedRow, expected_rows, file, node, number, span,
};
use crate::fixtures::reading;
use crate::fixtures::reading::SHOWN;
use ryo_language::{RelationsItem as _, SourceLocation};

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("source_location_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "source_location/input.json",
                include_bytes!(
                    "../../../../../../tests/fixtures/relations/source_location/input.json"
                ),
            )
        },
        expect: Expect::Value(13),
    },
    Case {
        name: CaseName("single_digit_spans_the_document_and_number"),
        word: Word::Succeeds,
        input: || {
            Source::sample(
                b"0",
                expected_rows(&[0_u32, 1].map(|id| SourceLocationExpectedRow {
                    id: node(id),
                    file: file(SHOWN),
                    span: span((1, 1), (1, 2)),
                    start_line: number(1),
                    end_line: number(1),
                    start_byte: number(0),
                    end_byte: number(1),
                    start_column: number(0),
                    end_column: number(1),
                }))
                .rows,
            )
        },
        expect: Expect::Value(2),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::source_location::item::",
        stringify!(SourceLocationItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    check_with(source, SourceLocation::kinds(), |path, source| {
        point
            .verify_once(|| reader.read_at::<SourceLocation>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
