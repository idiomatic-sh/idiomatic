//! Check `mapping` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::Mapping;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("mapping_populated"),
        word: Word::Succeeds,
        input: || "module m\nrequire (\n example.com/x v1.0.0\n)\n",
        expect: Expect::Value(2),
    },
    Case {
        name: CaseName("mapping_boundary"),
        word: Word::Succeeds,
        input: || "module m\n",
        expect: Expect::Value(1),
    },
];

#[test]
fn succeeds() {
    check(
        &fixture::<Mapping>(
            "mapping/go.mod",
            include_str!("../../../../../../tests/fixtures/relations/mapping/input.go.mod"),
        ),
        "mapping",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(reading::<Mapping>("go.mod", source).rows))
    });
}
