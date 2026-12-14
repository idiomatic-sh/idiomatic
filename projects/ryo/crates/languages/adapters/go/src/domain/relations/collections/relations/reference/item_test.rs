//! Check `reference` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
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
    check(
        &fixture::<Reference>(
            "reference/input.go",
            include_str!("../../../../../../tests/fixtures/relations/reference/input.go"),
        ),
        "reference",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<Reference>("item.go", source).rows))
    });
}
