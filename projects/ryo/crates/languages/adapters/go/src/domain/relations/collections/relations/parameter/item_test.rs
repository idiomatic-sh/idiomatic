//! Check `parameter` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::Parameter;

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
    check(
        &fixture::<Parameter>(
            "parameter/input.go",
            include_str!("../../../../../../tests/fixtures/relations/parameter/input.go"),
        ),
        "parameter",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<Parameter>("item.go", source).rows))
    });
}
