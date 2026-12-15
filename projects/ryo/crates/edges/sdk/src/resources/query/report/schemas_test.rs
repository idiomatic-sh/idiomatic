//! Schema tests for `query report`.
use super::{RoundCountSchema, RoundCountSchemaError};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_table::table::types::Count;

/// Input type alias matching the `schemas-test` template.
type Input = Count;
/// Output value type alias matching the `schemas-test` template.
type Value = usize;
/// Failure type alias matching the `schemas-test` template.
type Failure = RoundCountSchemaError;

/// Rows testing report round count schema acceptance and refusal.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("accepts a positive round count"),
        word: Word::Succeeds,
        input: || Count::from(1_usize),
        expect: Expect::Value(1_usize),
    },
    Case {
        name: CaseName("refuses a zero round count"),
        word: Word::Refuses,
        input: || Count::from(0_usize),
        expect: Expect::Error(RoundCountSchemaError::Zero),
    },
];

/// Converts one round count through the schema.
fn subject(rounds: Count) -> Result<usize, RoundCountSchemaError> {
    let checked = Count::try_from(RoundCountSchema { rounds })?;
    Ok(usize::from(checked))
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}
