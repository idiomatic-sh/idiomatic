//! A call's arguments are read as the types their parameters declare, and bound parameters are substituted.

use super::service::{scalar_matches, substitute_value};
use super::types::{Bindings, FragmentBindingKey, ScalarMatch};
use crate::ArgumentValue;
use crate::{TypeName, WrittenLiteral, WrittenParameter};
use ryo_relations::Integer;

/// What a row asks of the service.
#[derive(Clone, Copy)]
enum Scenario {
    /// A number given for an `integer` parameter.
    NumberForInteger,
    /// A text given for an `integer` parameter.
    TextForInteger,
    /// A parameter the call binds.
    BoundParameter,
    /// A parameter the call does not bind.
    UnboundParameter,
}

/// Whether the answer is the one the row expects of the value.
type Value = bool;

/// What a row asks of the service.
type Input = Scenario;

fn subject(scenario: Input) -> Value {
    let integer = TypeName::from(String::from("integer"));
    let parameter = ArgumentValue::Parameter(WrittenParameter::from(String::from("limit")));
    let mut bindings = Bindings::default();
    let previous = bindings.0.insert(
        FragmentBindingKey("limit".into()),
        ArgumentValue::Number(Integer::from(3)),
    );
    assert!(previous.is_none());
    match scenario {
        Scenario::NumberForInteger => {
            scalar_matches(&integer, &ArgumentValue::Number(Integer::from(1)), &[])
                == ScalarMatch::Matches
        }
        Scenario::TextForInteger => {
            scalar_matches(
                &integer,
                &ArgumentValue::Text(WrittenLiteral::from(String::from("x"))),
                &[],
            ) == ScalarMatch::Matches
        }
        Scenario::BoundParameter => {
            substitute_value(&parameter, &bindings) == ArgumentValue::Number(Integer::from(3))
        }
        Scenario::UnboundParameter => {
            substitute_value(&parameter, &Bindings::default()) == parameter
        }
    }
}

#[test]
fn a_number_is_read_as_an_integer_parameter() {
    assert!(subject(Scenario::NumberForInteger));
}

#[test]
fn a_text_is_not_read_as_an_integer_parameter() {
    assert!(!subject(Scenario::TextForInteger));
}

#[test]
fn a_bound_parameter_is_replaced_by_its_value() {
    assert!(subject(Scenario::BoundParameter));
}

#[test]
fn an_unbound_parameter_is_left_as_written() {
    assert!(subject(Scenario::UnboundParameter));
}
