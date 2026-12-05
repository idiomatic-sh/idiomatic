//! Conversion cases for the rows in.

use super::value::RowsIn;
use crate::cases::{Case, Word, run};

/// Round-trip the full-width value through both conversions.
const CASES: &[Case<u64, u64>] = &[Case {
    name: "rows_in_round_trip",
    word: Word::Succeeds,
    input: u64::MAX,
    expect: u64::MAX,
}];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        u64::from(RowsIn::from(input))
    });
}
