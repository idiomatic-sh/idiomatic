//! Check `reference` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::Reference;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("reference_populated"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(){ g() }\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("reference_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::reference::item::",
        stringify!(ReferenceItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "reference/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/reference/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Reference>(path, input))
        .expect("one worker fill");
    check(
        &reading::reading::<Reference>(&sample, path, input),
        "reference",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Reference>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
