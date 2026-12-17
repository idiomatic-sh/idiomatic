//! Check `source_location` through the same reader used by the worker.
use super::super::fixtures::contract::Source;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract;
use crate::fixtures::contract::SourceLocationExpectedRow;
use crate::fixtures::reading::SHOWN;
use crate::inbound::use_cases::walk::fixtures::FillProbe;
use ryo_language::SourceLocation;
use ryo_language::TreesServicePort as FileTrees;
use ryo_replay::PointProbe;

type Input = Source;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("source_location_fixture_matches_the_pinned_rows"),
        word: Word::Succeeds,
        input: || {
            Source::Fixture(
                "source_location",
                include_str!("../../../../../../tests/fixtures/relations/source_location/input.rs"),
            )
        },
        expect: Expect::Value(15),
    },
    Case {
        name: CaseName("empty_file_has_one_zero_width_location"),
        word: Word::Succeeds,
        input: || {
            Source::Example(
                "",
                contract::expected_rows(&[SourceLocationExpectedRow {
                    id: contract::node(0),
                    file: contract::file(SHOWN),
                    span: contract::span((1, 1), (1, 1)),
                    start_line: contract::number(1),
                    end_line: contract::number(1),
                    start_byte: contract::number(0),
                    end_byte: contract::number(0),
                    start_column: contract::number(0),
                    end_column: contract::number(0),
                }])
                .rows,
            )
        },
        expect: Expect::Value(1),
    },
];

fn subject(source: Input) -> Value {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::source_location::item::",
        stringify!(SourceLocationItem),
        ".fill"
    ));
    let worker = crate::fixtures::contracts::walk_with(point.worker());
    let reader = FillProbe::new(
        &worker,
        (point.storage()).clone(),
        FileTrees::empty(&ryo_provider_fixtures::trees(point.storage())),
    );
    super::super::fixtures::contract::check(source, |path, text| {
        point
            .verify_once(|| reader.read::<SourceLocation>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
