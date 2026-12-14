//! Check `string_literal` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::StringLiteral;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("string_literal_populated"),
        word: Word::Succeeds,
        input: || "package p\nvar a = \"s\"\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("string_literal_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    check(
        &fixture::<StringLiteral>(
            "string_literal/input.go",
            include_str!("../../../../../../tests/fixtures/relations/string_literal/input.go"),
        ),
        "string_literal",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            reading::<StringLiteral>("item.go", source).rows,
        ))
    });
}
