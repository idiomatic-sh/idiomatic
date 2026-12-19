//! Cases for `ModelService`: clearing empties both vectors while keeping their capacity.
use super::interface::ModelServicePort;
use super::types::JsonModel;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::Integer;
use ryo_language::Offset;
use ryo_replay::PointProbe;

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
    super::factory::new(QuietKit).clear(&mut model);
    model.places.is_empty()
        && model.line_starts.is_empty()
        && model.places.capacity() >= cap_places
        && model.line_starts.capacity() >= cap_lines
}

/// Each implementation clears both indexes, including a nonzero first entry.
fn check(service: &impl ModelServicePort) {
    let mut model = JsonModel {
        places: vec![Integer::from(2_i64), Integer::from(3_i64)],
        line_starts: vec![Offset::from(7_u32)],
    };
    let expected = JsonModel {
        places: Vec::new(),
        line_starts: Vec::new(),
    };
    assert_ne!(model, expected);
    service.clear(&mut model);
    assert_eq!(model, expected);
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    let point = PointProbe::new("ryo_json::domain::model::service::ModelService.clear");
    point
        .verify_once(|| check(&super::factory::new(point.worker())))
        .expect("one model reset");

    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
