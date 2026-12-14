//! Check `source_location` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contracts::probe;
use crate::fixtures::reading::{
    SourceLocationExpectedRow, expected_rows, file, node, number, span,
};
use crate::fixtures::relations;
use ryo_language::SourceLocation;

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
                expected_rows(&[SourceLocationExpectedRow {
                    id: node(0),
                    file: file("item.py"),
                    span: span((1, 1), (1, 1)),
                    start_line: number(1),
                    end_line: number(1),
                    start_byte: number(0),
                    end_byte: number(0),
                    start_column: number(0),
                    end_column: number(0),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

/// Read and compare every case through the selected catalog relation.
fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::source_location::item::",
        stringify!(SourceLocationItem),
        ".fill"
    ));
    let reader = probe(point.worker(), point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.reading::<SourceLocation>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
