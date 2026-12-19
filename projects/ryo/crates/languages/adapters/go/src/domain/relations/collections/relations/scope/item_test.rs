//! Check `scope` through the worker's configured reader.

use super::super::fixtures::contract;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::reading;
use ryo_language::Scope;
use ryo_replay::PointProbe;
type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("scope_populated"),
        word: Word::Succeeds,
        input: || "package p\nfunc f(){}\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("scope_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(1),
    },
];

#[test]
fn succeeds() {
    let point = PointProbe::new(concat!(
        env!("CARGO_CRATE_NAME"),
        "::domain::relations::collections::relations::scope::item::",
        stringify!(ScopeItem),
        ".fill"
    ));
    let reader = reading::new(point.worker(), point.storage());
    let path = "scope/input.go";
    let input = include_str!("../../../../../../tests/fixtures/relations/scope/input.go");
    let sample = point
        .verify_once(|| reader.reading::<Scope>(path, input))
        .expect("one worker fill");
    contract::check(&reading::reading::<Scope>(&sample, path, input), "scope");
    cases::run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            point
                .verify_once(|| reader.reading::<Scope>("item.go", source))
                .expect("one worker fill")
                .rows,
        ))
    });
}
