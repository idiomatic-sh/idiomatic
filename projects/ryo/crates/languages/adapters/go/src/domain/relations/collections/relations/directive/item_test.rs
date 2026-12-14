//! Check `directive` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::Directive;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("directive_populated"),
        word: Word::Succeeds,
        input: || "//go:build linux\n\npackage p\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("directive_boundary"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    check(
        &fixture::<Directive>(
            "directive/input.go",
            include_str!("../../../../../../tests/fixtures/relations/directive/input.go"),
        ),
        "directive",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<Directive>("item.go", source).rows))
    });
}
