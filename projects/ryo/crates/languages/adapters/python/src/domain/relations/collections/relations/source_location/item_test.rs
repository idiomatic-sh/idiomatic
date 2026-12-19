//! Check `source_location` through the same reader used by the worker.
use super::super::fixtures::contract;
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading::SourceLocationExpectedRow;
use crate::fixtures::{contracts, reading, relations};
use ryo_language::SourceLocation;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("source_location_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                &[(
                    "input.py",
                    include_str!(
                        "../../../../../../tests/fixtures/relations/source_location/input.py"
                    ),
                )],
                relations::named("source_location"),
            )
        },
        expect: Expect::Value(22),
    },
    Case {
        name: CaseName("empty_module_has_one_zero_width_location"),
        word: Word::Succeeds,
        input: || {
            Source::Sample(
                "",
                reading::expected_rows(&[SourceLocationExpectedRow {
                    id: reading::node(0),
                    file: reading::file("item.py"),
                    span: reading::span((1, 1), (1, 1)),
                    start_line: reading::number(1),
                    end_line: reading::number(1),
                    start_byte: reading::number(0),
                    end_byte: reading::number(0),
                    start_column: reading::number(0),
                    end_column: reading::number(0),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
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
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
