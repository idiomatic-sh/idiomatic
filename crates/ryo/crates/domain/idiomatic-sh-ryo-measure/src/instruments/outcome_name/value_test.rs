//! Conversion cases for the outcome name.

use super::value::OutcomeName;
use crate::cases::{Case, Word, run};

/// Round-trip the full-width value through both conversions.
const CASES: &[Case<&'static str, &'static str>] = &[Case {
    name: "outcome_name_round_trip",
    word: Word::Succeeds,
    input: "example.é",
    expect: "example.é",
}];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        <&'static str>::from(OutcomeName::from(input))
    });
}
