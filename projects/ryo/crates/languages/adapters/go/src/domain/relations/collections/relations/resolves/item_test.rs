//! Check `resolves` through the worker's configured reader.

use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Resolves;
use ryo_replay::PointProbe;
type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("resolves_populated"),
        word: Word::Succeeds,
        input: || "package p\ntype T int\nvar x T\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("resolves_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::resolves::item::",
        stringify!(ResolvesItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "resolves/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/resolves/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Resolves>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<Resolves>(&sample, path, input),
        "resolves",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Resolves>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
