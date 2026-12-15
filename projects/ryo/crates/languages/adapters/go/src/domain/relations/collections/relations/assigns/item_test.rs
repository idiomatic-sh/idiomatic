//! Check `assigns` through the worker's configured reader.
use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Assigns;
use ryo_replay::PointProbe;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("assigns_populated"),
        word: Word::Succeeds,
        input: || "package p\nvar a = \"s\"\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("assigns_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::assigns::item::",
        stringify!(AssignsItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "assigns/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/assigns/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Assigns>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<Assigns>(&sample, path, input),
        "assigns",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Assigns>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
