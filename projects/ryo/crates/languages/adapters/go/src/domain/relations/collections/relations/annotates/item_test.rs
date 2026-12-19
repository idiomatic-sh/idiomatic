//! Check `annotates` through the worker's configured reader.

use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Annotates;
use ryo_replay::PointProbe;
type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("annotates_populated"),
        word: Word::Succeeds,
        input: || "package p\nvar a int\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("annotates_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::annotates::item::",
        stringify!(AnnotatesItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "annotates/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/annotates/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Annotates>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<Annotates>(&sample, path, input),
        "annotates",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Annotates>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
