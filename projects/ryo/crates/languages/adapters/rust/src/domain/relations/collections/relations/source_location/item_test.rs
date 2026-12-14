//! Check `source_location` through the same reader used by the worker.

use super::super::fixtures::contract::{Source, check};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::SourceLocation;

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
        input: || Source::EmptyFile,
        expect: Expect::Value(1),
    },
];

fn subject(source: Input) -> Value {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::source_location::item::",
        stringify!(SourceLocationItem),
        ".fill"
    ));
    let worker = crate::fixtures::contracts::walk_with(point.worker());
    let reader =
        crate::inbound::use_cases::walk::fixtures::FillProbe::new(&worker, point.storage());
    check(source, |path, text| {
        point
            .verify_once(|| reader.read::<SourceLocation>(path, text))
            .expect("one worker fill")
    })
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |source| Ok(subject(source)));
}
