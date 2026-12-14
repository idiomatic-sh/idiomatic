//! Check `static_call` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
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
    check(
        &fixture::<StaticCall>(
            "static_call/input.go",
            include_str!("../../../../../../tests/fixtures/relations/static_call/input.go"),
        ),
        "static_call",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<StaticCall>("item.go", source).rows))
    });
}
