//! Unit cases for `FieldsService`.
use super::interface::FieldsServicePort;
use super::types::Field;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::FieldCode;
use ryo_language::NameText;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as _;
use ryo_language::connection::concepts::vocabulary::types::FieldNames;
use strum::IntoEnumIterator as _;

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
        Scenario::SequentialCodes => {
            let names = super::factory::new(QuietKit).names();
            let published = crate::fixtures::contracts::walk().vocabulary();
            published.fields == names
                && names.0.len() == Field::iter().count()
                && Field::iter().enumerate().all(|(idx, field)| {
                    usize::from(u16::from(FieldCode::from(field))) == idx
                        && names.0.get(idx).copied().map(<&str>::from) == Some(<&str>::from(field))
                })
        }
        Scenario::NoneField => {
            u16::from(FieldCode::from(Field::None)) == 0 && <&str>::from(Field::None) == "none"
        }
    }
}

#[test]
fn succeeds() {
    check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Field code order is fixed by the grammar vocabulary.
fn check(service: &impl FieldsServicePort) {
    let vocabulary = "none alternate argument arguments attributes block body callee cases check-type children closing-element closing-fragment consequent constraint declaration declarations decorators default discriminant element-type element-types elements exported expr-name expression expressions extends extends-type false-type finalizer handler id implements imported index-type init initializer key label left literal local members meta module-reference name name-type namespace object object-type opening-element opening-fragment operator options param parameter parameter-name parameters params properties property qualifier quasi quasis return-type right source specifiers super-class super-type-arguments tag test true-type type-annotation type-arguments type-name type-parameter type-parameters types update value";
    let expected = FieldNames(
        vocabulary
            .split_ascii_whitespace()
            .map(NameText::from)
            .collect(),
    );
    assert_eq!(service.names(), expected);
}
