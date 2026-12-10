//! Unit cases for `ModelService`.

use super::interface::Model as _;
use super::service::ModelService;
use super::types::{IndexState, ReadIndexes};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Offset;

/// Scenarios for clearing per-file read indexes.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Clearing empties bindings and lines while preserving capacity.
    ClearRetainsCapacity,
}

type Input = Scenario;
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("clearing_empties_indexes_and_resets_state"),
    word: Word::Succeeds,
    input: || Scenario::ClearRetainsCapacity,
    expect: Expect::Value(true),
}];

fn subject(scenario: Scenario) -> bool {
    match scenario {
        Scenario::ClearRetainsCapacity => {
            let mut indexes = ReadIndexes::default();
            indexes.bindings.get_mut().state = IndexState::Indexed;
            indexes.lines.get_mut().push(Offset::from(42_u32));
            ModelService.clear(&mut indexes);
            indexes.bindings.get_mut().state == IndexState::Pending
                && indexes.lines.get_mut().is_empty()
                && indexes.lines.get_mut().capacity() >= 1
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
