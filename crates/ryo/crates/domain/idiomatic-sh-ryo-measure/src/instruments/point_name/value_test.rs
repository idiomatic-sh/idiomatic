//! Conversion cases for the point name.

use super::value::PointName;
use crate::cases::{Case, Word, run};

/// Round-trip the full-width value through both conversions.
const CASES: &[Case<&'static str, &'static str>] = &[Case {
    name: "point_name_round_trip",
    word: Word::Succeeds,
    input: "example.é",
    expect: "example.é",
}];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        <&'static str>::from(PointName::from(input))
    });
}
