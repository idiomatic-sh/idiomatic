//! Unit cases for `FieldsService`.

use super::interface::Fields as _;
use super::service::FieldsService;
use super::types::Field;
use crate::cases::{Case, CaseName, Expect, Word, run};

/// Scenarios checking field numbering and names.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Every iterated field's code matches its sequential index.
    SequentialCodes,
    /// `Field::None` has code 0 and name `"none"`.
    NoneField,
}

type Input = Scenario;
type Value = bool;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("field_codes_match_enum_order"),
        word: Word::Succeeds,
        input: || Scenario::SequentialCodes,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("none_field_is_zero_named_none"),
        word: Word::Succeeds,
        input: || Scenario::NoneField,
        expect: Expect::Value(true),
    },
];

fn subject(scenario: Scenario) -> bool {
    match scenario {
        Scenario::SequentialCodes => FieldsService
            .fields()
            .enumerate()
            .all(|(idx, field)| usize::from(u16::from(FieldsService.field_bits(field))) == idx),
        Scenario::NoneField => {
            u16::from(FieldsService.field_bits(Field::None)) == 0
                && <&str>::from(FieldsService.field_name(Field::None)) == "none"
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
