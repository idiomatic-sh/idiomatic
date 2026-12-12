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

#[test]
fn binding_keeps_the_scalar_type_and_refuses_a_missing_actual() {
    use crate::{
        Check as _, CheckError,
        cases::{catalog, checker, request},
    };
    let kit = instrumentation::recording::Recorder::default();
    let service = checker(kit.clone());
    let modules = catalog(&[(
        "filter",
        "param wanted: string; output relation<file:file>; let hits=select file from \"function\" where kind=$wanted; return hits;",
    )]);
    let root = |args: &str| {
        format!(
            "import keep from \"filter\"; let result=keep({args}); emit result subject file key(file);"
        )
    };
    let answer = service
        .check(request(&root("wanted=\"node\""), &modules))
        .expect("a string argument binds");
    let crate::Expression::Select(select) = &answer.linked.steps[0].expression else {
        panic!("expected a linked select");
    };
    let [crate::Condition::Test(filter)] = select.filters.as_slice() else {
        panic!("expected exactly one filter");
    };
    let crate::WrittenOperand::Text(value) = &filter.right else {
        panic!("the bound argument must be a string");
    };
    assert_eq!(crate::program::service::spelling(value), "node");

    for (args, expected) in [
        ("", "missing scalar parameter `wanted`"),
        (
            "wanted=1",
            "parameter `wanted` has a value of the wrong type",
        ),
    ] {
        let Err(CheckError::Located { origin, error }) =
            service.check(request(&root(args), &modules))
        else {
            panic!("expected a located binding refusal for {args}");
        };
        let CheckError::Invalid { span, message } = *error else {
            panic!("expected invalid argument for {args}");
        };
        assert_eq!(message.to_string(), expected);
        assert_eq!(origin.span, span);
    }
    let snapshot = kit.snapshot().expect("balanced argument checks");
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = &thread.points["ryo_ryoql::binding::service::bind_arguments"];
    assert_eq!(point.calls, 3);
}
