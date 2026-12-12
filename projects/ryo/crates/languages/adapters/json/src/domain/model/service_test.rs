//! Cases for `ModelService`: clearing empties both vectors while keeping their capacity.

use super::interface::Model as _;
use super::service::ModelService;
use super::types::JsonModel;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{Integer, Offset};

/// Input count of pre-populated entries.
type Input = usize;
/// Whether both buffers are empty and retained their capacity.
type Value = bool;
/// Buffer resets never fail.
type Failure = ();

/// Test cases for `ModelService::clear`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("clear_empties_buffers_and_retains_capacity"),
    word: Word::Succeeds,
    input: || 8,
    expect: Expect::Value(true),
}];

/// Populates `count` items, clears the model, and checks emptiness plus capacity retention.
fn subject(count: Input) -> Value {
    let mut model = JsonModel::default();
    for idx in 0..count {
        model
            .places
            .push(Integer::from(i64::try_from(idx).unwrap_or(i64::MAX)));
        model
            .line_starts
            .push(Offset::from(u32::try_from(idx).unwrap_or(u32::MAX)));
    }
    let cap_places = model.places.capacity();
    let cap_lines = model.line_starts.capacity();
    ModelService::new(crate::fixtures::contract::QuietKit).clear(&mut model);
    model.places.is_empty()
        && model.line_starts.is_empty()
        && model.places.capacity() >= cap_places
        && model.line_starts.capacity() >= cap_lines
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
