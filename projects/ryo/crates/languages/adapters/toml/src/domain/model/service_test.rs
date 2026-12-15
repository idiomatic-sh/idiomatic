//! Unit cases for `ModelService`.

use super::interface::ModelServicePort;

use super::types::{ElementFact, EntryFact, MappingFact, Readability, TomlModel};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::key_slots::types::{Child, ChildKey, KeyId, KeyProbe, NamedKey};
use ryo_language::ValueKind;
use ryo_language::{Integer, MappingKind, Position};
use std::collections::HashMap;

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
    let owner = Position::from(0_u32);
    let occurrence = Position::from(1_u32);
    let ordinal = Integer::from(0_i64);
    model.entries.push(EntryFact {
        occurrence,
        kind: ValueKind::Sequence,
        owner,
        ordinal,
        value: Some(occurrence),
        readability: Readability::Readable,
    });
    model.elements.push(ElementFact {
        occurrence: Position::from(2_u32),
        kind: ValueKind::String,
        owner: occurrence,
        ordinal,
    });
    assert!(
        model
            .children
            .insert(
                ChildKey {
                    owner,
                    key: KeyId(2),
                    probe: KeyProbe(0)
                },
                NamedKey {
                    at: occurrence,
                    child: Child::Value
                }
            )
            .is_none()
    );
    assert!(model.counts.insert(owner, Integer::from(1_i64)).is_none());
    let capacities = |state: &TomlModel| {
        [
            state.mappings.capacity(),
            state.entries.capacity(),
            state.elements.capacity(),
            state.children.capacity(),
            state.counts.capacity(),
        ]
    };
    let before = capacities(&model);
    super::factory::new(
        crate::fixtures::contract::QuietKit,
        crate::domain::key_slots::factory::new(crate::fixtures::contract::QuietKit),
    )
    .clear(&mut model);
    model.mappings.is_empty()
        && model.entries.is_empty()
        && model.elements.is_empty()
        && model.children.is_empty()
        && model.counts.is_empty()
        && capacities(&model) == before
}

/// A model containing only ordinal state also needs to be cleared.
fn check(service: &impl ModelServicePort) {
    let mut model = TomlModel::default();
    assert!(
        model
            .counts
            .insert(Position::from(2_u32), Integer::from(5_i64))
            .is_none()
    );
    let expected = HashMap::new();
    assert_ne!(model.counts, expected);
    service.clear(&mut model);
    assert_eq!(model.counts, expected);
}

#[test]
fn succeeds() {
    check(&super::factory::new(
        crate::fixtures::contract::QuietKit,
        crate::domain::key_slots::factory::new(crate::fixtures::contract::QuietKit),
    ));
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
