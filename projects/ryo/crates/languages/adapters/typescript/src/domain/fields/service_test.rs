//! Unit cases for `FieldsService`.

use super::interface::{Fields as _, OrderedFieldNames as _};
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
    let service = FieldsService::new(crate::fixtures::contract::QuietKit);
    match scenario {
        Scenario::SequentialCodes => {
            let names = service.names();
            names.0.len() == service.fields().count()
                && service.fields().enumerate().all(|(idx, field)| {
                    usize::from(u16::from(service.field_bits(field))) == idx
                        && names.0.get(idx) == Some(&service.field_name(field))
                })
        }
        Scenario::NoneField => {
            u16::from(service.field_bits(Field::None)) == 0
                && <&str>::from(service.field_name(Field::None)) == "none"
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
