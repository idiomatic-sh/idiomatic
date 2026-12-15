//! Check `source_location` through the worker's configured reader.
use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::SourceLocation;
use ryo_replay::PointProbe;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("source_location_populated"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(6),
    },
    Case {
        name: CaseName("source_location_boundary"),
        word: Word::Succeeds,
        input: || "package p",
        expect: Expect::Value(5),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::source_location::item::",
        stringify!(SourceLocationItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "source_location/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/source_location/input.go");
    let finished = PointProbe::new("go.walk.finished");
    let measured = reading::new(finished.worker(), finished.storage());
    let completed = finished
        .verify_once(|| measured.reading::<SourceLocation>(path, input))
        .expect("the worker finishes the tree exactly once");
    contract::check(
        &reading::reading::<SourceLocation>(&completed, path, input),
        "source_location",
    );
    let sample = point
        .verify_once(|| reader.reading::<SourceLocation>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<SourceLocation>(&sample, path, input),
        "source_location",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<SourceLocation>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
