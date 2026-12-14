//! Check `entry` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::Entry;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("entry_populated"),
        word: Word::Succeeds,
        input: || "module m\nrequire example.com/x v1.0.0\n",
        expect: Expect::Value(1),
    },
    Case {
        name: CaseName("entry_boundary"),
        word: Word::Succeeds,
        input: || "module m\n",
        expect: Expect::Value(0),
    },
];

#[test]
fn succeeds() {
    check(
        &fixture::<Entry>(
            "entry/go.mod",
            include_str!("../../../../../../tests/fixtures/relations/entry/input.go.mod"),
        ),
        "entry",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<Entry>("go.mod", source).rows))
    });
}
