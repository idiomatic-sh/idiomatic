//! Conversion cases for the rows out.

use super::value::RowsOut;
use crate::cases::{Case, Word, run};

/// Round-trip the full-width value through both conversions.
const CASES: &[Case<u64, u64>] = &[Case {
    name: "rows_out_round_trip",
    word: Word::Succeeds,
    input: u64::MAX,
    expect: u64::MAX,
}];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        u64::from(RowsOut::from(input))
    });
}
