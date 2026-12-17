//! Check `parameter` through the worker's configured reader.

use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Parameter;
use ryo_replay::PointProbe;
type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("parameter_populated"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(a,b int){}\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("parameter_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::parameter::item::",
        stringify!(ParameterItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "parameter/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/parameter/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Parameter>(path, input))
        .expect("one worker fill");
    contract::check(
        &reading::reading::<Parameter>(&sample, path, input),
        "parameter",
    );
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Parameter>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
