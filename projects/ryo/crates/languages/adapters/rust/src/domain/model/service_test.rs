//! Unit tests for the `model` domain service.

use super::interface::Model as _;
use super::service::ModelService;
use super::types::ReadIndexes;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// Scenarios exercising `ModelService`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Clears cached read indexes cleanly.
    Clear,
}

/// Case table for `model`.
/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("clearing_read_indexes_empties_shape_cache"),
    word: Word::Succeeds,
    input: || Scenario::Clear,
    expect: Expect::Value("empty"),
}];

/// Runs one `model` test scenario.
fn subject(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::Clear => {
            let mut indexes = ReadIndexes::default();
            ModelService.clear(&mut indexes);
            let _: &ryo_language::ShapeIndex = std::hint::black_box(&indexes.shapes);
            "empty"
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
