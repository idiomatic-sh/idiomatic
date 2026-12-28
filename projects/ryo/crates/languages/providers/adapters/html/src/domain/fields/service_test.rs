//! Verify ordered HTML5 field names through `FieldsServicePort`.

use super::interface::FieldsServicePort;
use super::types::Field;
use crate::cases::{self, Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::FieldCode;
use strum::EnumCount as _;

type Input = ();
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("field_names_match_enum_count"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value(Field::COUNT),
}];

fn check(service: &impl FieldsServicePort) {
    let names = service.names();
    assert_eq!(names.0.len(), Field::COUNT);
    assert_eq!(FieldCode::from(Field::None), FieldCode(0_u16));
    assert_eq!(FieldCode::from(Field::Attribute), FieldCode(1_u16));
    assert_eq!(FieldCode::from(Field::Content), FieldCode(2_u16));
}

fn subject((): Input) -> Value {
    let service = super::factory::new(QuietKit);
    service.names().0.len()
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
