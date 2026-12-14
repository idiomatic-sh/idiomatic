//! Check `static_call` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading;
use ryo_language::StaticCall;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("static_call_populated"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(){ g() }\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("static_call_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = ryo_replay::PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::static_call::item::",
        stringify!(StaticCallItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "static_call/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/static_call/input.go");
    let sample = point
        .verify_once(|| reader.reading::<StaticCall>(path, input))
        .expect("one worker fill");
    check(
        &reading::reading::<StaticCall>(&sample, path, input),
        "static_call",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<StaticCall>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
