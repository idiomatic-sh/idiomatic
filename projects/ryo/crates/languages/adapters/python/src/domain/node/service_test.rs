//! Unit tests for `NodeServicePort`: ASDL field coordinate mapping.

use super::interface::NodeServicePort;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::fixtures::contract::QuietKit;
use ryo_language::FieldCode;

type Input = Field;
type Value = u16;
type Failure = ();

/// The field codes are the fixed Python grammar vocabulary ordinals used in the file table.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("absent_field_has_zero_code"),
        word: Word::Succeeds,
        input: || Field::None,
        expect: Expect::Value(0),
    },
    Case {
        name: CaseName("annotation_has_its_grammar_code"),
        word: Word::Succeeds,
        input: || Field::Annotation,
        expect: Expect::Value(13),
    },
];

fn subject(service: &impl NodeServicePort, field: Input) -> Value {
    u16::from(service.field_code(field))
}

fn check(service: &impl NodeServicePort) {
    assert_eq!(service.field_code(Field::Targets), FieldCode::from(10_u16));
}

#[test]
fn succeeds() {
    let service = super::factory::new(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |field| Ok(subject(&service, field)));
}
