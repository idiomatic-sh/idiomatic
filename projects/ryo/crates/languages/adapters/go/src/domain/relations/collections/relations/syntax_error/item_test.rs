//! Check `syntax_error` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::SyntaxError;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("syntax_error_populated"),
        word: Word::Succeeds,
        input: || "package p\nfunc (\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("syntax_error_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    check(
        &fixture::<SyntaxError>(
            "syntax_error/input.go",
            include_str!("../../../../../../tests/fixtures/relations/syntax_error/input.go"),
        ),
        "syntax_error",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<SyntaxError>("item.go", source).rows))
    });
}
