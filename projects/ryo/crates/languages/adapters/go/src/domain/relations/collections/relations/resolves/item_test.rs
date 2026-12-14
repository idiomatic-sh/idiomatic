//! Check `resolves` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::Resolves;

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
    let point = ryo_replay::PointProbe::new(concat!(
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
    check(
        &reading::reading::<Resolves>(&sample, path, input),
        "resolves",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Resolves>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
