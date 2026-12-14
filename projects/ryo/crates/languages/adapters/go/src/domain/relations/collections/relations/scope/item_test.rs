//! Check `scope` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::Scope;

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
    check(
        &fixture::<Scope>(
            "scope/input.go",
            include_str!("../../../../../../tests/fixtures/relations/scope/input.go"),
        ),
        "scope",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<Scope>("item.go", source).rows))
    });
}
