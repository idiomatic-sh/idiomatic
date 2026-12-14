//! Check `inherits` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::Inherits;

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
    check(
        &fixture::<Inherits>(
            "inherits/input.go",
            include_str!("../../../../../../tests/fixtures/relations/inherits/input.go"),
        ),
        "inherits",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<Inherits>("item.go", source).rows))
    });
}
