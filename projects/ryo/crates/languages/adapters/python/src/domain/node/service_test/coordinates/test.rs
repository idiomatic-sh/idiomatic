//! The node index port maps syntax positions and ASDL fields to table coordinates.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::labels::types::Field;
use crate::domain::node::interface::NodeIndexServicePort;
use crate::fixtures::contract::QuietKit;
use ryo_language::Count;
use ryo_language::FieldCode;
use ryo_language::Position;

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

fn subject(service: &impl NodeIndexServicePort, field: Input) -> Value {
    u16::from(service.field_code(field))
}

fn check(service: &impl NodeIndexServicePort) {
    assert_eq!(service.index_of(Position::from(3)), Count::from(3_usize));
    assert_eq!(service.field_code(Field::Targets), FieldCode::from(10_u16));
}

#[test]
fn succeeds() {
    let service = super::super::super::factory::new(crate::fixtures::contracts::cells(), QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |field| Ok(subject(&service, field)));
}
