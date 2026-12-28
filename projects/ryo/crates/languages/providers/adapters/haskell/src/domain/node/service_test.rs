//! Verify Haskell field-code encoding through `NodeServicePort`.

use super::interface::NodeServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::fixtures::contract::QuietKit;
use ryo_language::FieldCode;

type Input = Field;
type Value = FieldCode;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("none_maps_to_zero"),
        word: Word::Succeeds,
        input: || Field::None,
        expect: Expect::Value(FieldCode(0_u16)),
    },
    Case {
        name: CaseName("alias_maps_to_one"),
        word: Word::Succeeds,
        input: || Field::Alias,
        expect: Expect::Value(FieldCode(1_u16)),
    },
];

fn check(service: &impl NodeServicePort) {
    assert_eq!(service.field_code(Field::None), FieldCode(0_u16));
    assert_eq!(service.field_code(Field::Alias), FieldCode(1_u16));
}

fn subject(field: Input) -> Value {
    let service = super::factory::new(QuietKit);
    service.field_code(field)
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
