//! Check `source_location` through the worker's production reader.

use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::SourceLocationExpectedRow;
use crate::fixtures::reading::SHOWN;
use crate::fixtures::{contract, reading};
use ryo_language::RelationsItem as _;
use ryo_language::SourceLocation;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("source_location_matches_the_typed_fixture"),
        word: Word::Succeeds,
        input: || {
            Source::fixture(
                "source_location/input.html",
                include_bytes!(
                    "../../../../../../tests/fixtures/relations/source_location/input.html"
                ),
            )
        },
        expect: Expect::Value(43),
    },
    Case {
        name: CaseName("empty_document_locates_only_the_two_explicit_roots"),
        word: Word::Succeeds,
        input: || {
            Source::sample(
                b"",
                contract::expected_rows(&[0_u32, 1].map(|id| SourceLocationExpectedRow {
                    id: contract::node(id),
                    file: contract::file(SHOWN),
                    span: contract::span((1, 1), (1, 1)),
                    start_line: contract::number(1),
                    end_line: contract::number(1),
                    start_byte: contract::number(0),
                    end_byte: contract::number(0),
                    start_column: contract::number(0),
                    end_column: contract::number(0),
                }))
                .rows,
            )
        },
        expect: Expect::Value(2),
    },
];

/// Run the typed reader against the case's full reference.
fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::source_location::item::",
        stringify!(SourceLocationItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    super::super::fixtures::contract::check_with(source, SourceLocation::KINDS, |path, source| {
        point
            .verify_once(|| reader.read_at::<SourceLocation>(path, source))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
