//! Unit cases for `ModelService`.

use super::interface::Model as _;
use super::service::ModelService;
use super::types::{MappingFact, TomlModel};
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{Integer, MappingKind, Position};

/// Case input type.
type Input = ();
/// Case value type: whether clearing empties all tables while preserving capacity.
type Value = bool;
/// Infallible unit test.
type Failure = ();

/// Table of `model` service cases.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("clear_empties_tables_and_retains_capacity"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(true),
}];

/// Runs `ModelService::clear` on a populated model.
fn subject((): Input) -> Value {
    let mut model = TomlModel::default();
    model.mappings.push(MappingFact {
        id: Position::from(0_u32),
        kind: MappingKind::Standard,
        owner: Position::from(0_u32),
        ordinal: Integer::from(0_i64),
    });
    let capacity = model.mappings.capacity();
    ModelService.clear(&mut model);
    model.mappings.is_empty() && model.mappings.capacity() >= capacity
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
