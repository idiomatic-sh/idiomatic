//! Check `defines` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::Defines;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("defines_populated"),
        word: Word::Succeeds,
        input: || "package p\nvar a,b int\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("defines_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    check(
        &fixture::<Defines>(
            "defines/input.go",
            include_str!("../../../../../../tests/fixtures/relations/defines/input.go"),
        ),
        "defines",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<Defines>("item.go", source).rows))
    });
}
