//! Check `inherits` through the worker's configured reader.

use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Inherits;
use ryo_replay::PointProbe;
type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("inherits_populated"),
        word: Word::Succeeds,
        input: || "package p\ntype S struct { T }\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("inherits_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::inherits::item::",
        stringify!(InheritsItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "inherits/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/inherits/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Inherits>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<Inherits>(&sample, path, input),
        "inherits",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Inherits>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
