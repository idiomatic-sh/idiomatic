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
                ryo_language::Relation::SourceLocation,
                "source_location/input.md",
                include_bytes!(
                    "../../../../../../tests/fixtures/relations/source_location/input.md"
                ),
            )
        },
        expect: Expect::Value(14),
    },
    Case {
        name: CaseName("empty_file_preserves_the_root_location"),
        word: Word::Succeeds,
        input: || {
            Source::sample(
                b"",
                expected_rows(&[0_u32].map(|id| SourceLocationExpectedRow {
                    id: node(id),
                    file: file(SHOWN),
                    span: span((1, 1), (1, 1)),
                    start_line: number(1),
                    end_line: number(1),
                    start_byte: number(0),
                    end_byte: number(0),
                    start_column: number(0),
                    end_column: number(0),
                }))
                .rows,
            )
        },
        expect: Expect::Value(1),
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
