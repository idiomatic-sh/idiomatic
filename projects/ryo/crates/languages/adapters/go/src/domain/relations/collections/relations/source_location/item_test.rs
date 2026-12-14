//! Check `source_location` through the worker's configured reader.

use super::super::fixtures::contract::check;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::reading::{fixture, reading};
use ryo_language::SourceLocation;

type Input = &'static str;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("source_location_populated"),
        word: Word::Succeeds,
        input: || "package p\n",
        expect: Expect::Value(6),
    },
    Case {
        name: CaseName("source_location_boundary"),
        word: Word::Succeeds,
        input: || "package p",
        expect: Expect::Value(5),
    },
];

#[test]
fn succeeds() {
    check(
        &fixture::<SourceLocation>(
            "source_location/input.go",
            include_str!("../../../../../../tests/fixtures/relations/source_location/input.go"),
        ),
        "source_location",
    );
    run(CASES, Word::Succeeds, |source| {
        Ok(usize::from(
            reading::<SourceLocation>("item.go", source).rows,
        ))
    });
}
