//! Check `assigns` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::Assigns;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("assigns_populated"),
        word: Word::Succeeds,
        input: || "package p\nvar a = \"s\"\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("assigns_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    check(
        &fixture::<Assigns>(
            "assigns/input.go",
            include_str!("../../../../../../tests/fixtures/relations/assigns/input.go"),
        ),
        "assigns",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<Assigns>("item.go", source).rows))
    });
}
