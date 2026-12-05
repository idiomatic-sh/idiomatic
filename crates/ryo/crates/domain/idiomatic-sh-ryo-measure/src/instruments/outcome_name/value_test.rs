//! Conversion cases for the outcome name.

use super::value::OutcomeName;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// The input to a case.
type Input = &'static str;
/// The answer compared by the runner.
type Value = &'static str;
/// An opaque value that changed after decoding and encoding again.
type Failure = OutcomeName;

/// Exercises the case through the public measurement contract.
fn subject(input: Input) -> Result<Value, Failure> {
    let encoded = OutcomeName::from(input);
    let decoded = <&str>::from(encoded);
    if OutcomeName::from(decoded) == encoded {
        Ok(decoded)
    } else {
        Err(encoded)
    }
}

/// Round-trip the full-width value through both conversions.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("outcome_name_round_trip"),
    word: Word::Succeeds,
    input: || "example.é",
    expect: Expect::Value("example.é"),
}];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
