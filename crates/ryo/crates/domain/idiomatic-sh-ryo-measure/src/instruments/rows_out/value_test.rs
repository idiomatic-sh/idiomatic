//! Conversion cases for the rows out.

use super::value::RowsOut;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// The input to a case.
type Input = u64;
/// The answer compared by the runner.
type Value = u64;
/// An opaque value that changed after decoding and encoding again.
type Failure = RowsOut;

/// Exercises the case through the public measurement contract.
fn subject(input: Input) -> Result<Value, Failure> {
    let encoded = RowsOut::from(input);
    let decoded = u64::from(encoded);
    if RowsOut::from(decoded) == encoded {
        Ok(decoded)
    } else {
        Err(encoded)
    }
}

/// Round-trip the full-width value through both conversions.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("rows_out_round_trip"),
    word: Word::Succeeds,
    input: || u64::MAX,
    expect: Expect::Value(u64::MAX),
}];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, subject);
}
