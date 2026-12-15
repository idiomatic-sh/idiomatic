//! Check `defines` through the worker's configured reader.
use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Defines;
use ryo_replay::PointProbe;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("defines_populated"),
        word: Word::Succeeds,
        input: || "package p\nvar a,b int\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("defines_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::defines::item::",
        stringify!(DefinesItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "defines/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/defines/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Defines>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<Defines>(&sample, path, input),
        "defines",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Defines>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
