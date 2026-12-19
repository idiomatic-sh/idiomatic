//! A call's arguments are read as the types their parameters declare, and bound parameters are substituted.
use super::interface::FragmentBindingServicePort as _;
use crate::cases_test as cases;
use crate::check::errors::CheckError;
use crate::check::interface::CheckServicePort as _;
use crate::fragment_binding::types::BoundArguments;
use crate::fragment_binding::types::CallSite;
use crate::fragment_binding::types::FragmentBindingKey;
use crate::query_syntax::types::ArgumentValue;
use crate::query_syntax::types::Condition;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::WrittenOperand;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryView;
use crate::remapping::types::ParameterCheck;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::cells::types::Integer;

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
    let fragment = "param limit: integer; output relation<file:file>; let rows=select file from \"function\"; return rows;";
    let modules = cases::catalog(&[("limits", fragment)]);
    let args = match scenario {
        Scenario::NumberForInteger => "1",
        Scenario::TextForInteger => "\"x\"",
        Scenario::BoundParameter | Scenario::UnboundParameter => "$limit",
    };
    let source = format!(
        r#"import run from "limits"; let a=run(limit={args}); emit a subject file key(file);"#
    );
    let mut program = cases::parser().read(source.as_str().into()).expect("call");
    let Expression::Call(call) = &mut program.steps[0].expression else {
        panic!("call")
    };
    let original = call.arguments[0].value.clone();
    let binder = super::factory::new(Off);
    let mut inherited = BoundArguments::default();
    let root = cases::request(&source, &modules);
    let id = QuerySourceId::from(QueryView::from("limits"));
    let parsed = cases::parser()
        .read_bundle(&root.text)
        .expect("parsed inputs");
    match scenario {
        Scenario::NumberForInteger | Scenario::TextForInteger => match binder.bind_arguments(
            &[],
            CallSite {
                source: &id,
                trace: &[],
            },
            &parsed.fragments[&id],
            call,
            &[],
            &inherited,
        ) {
            Ok(answer) => {
                answer.parameters.0.get("limit") == Some(&ArgumentValue::Number(Integer::from(1)))
            }
            Err(error) => {
                assert_eq!(
                    error.to_string(),
                    "parameter `limit` has a value of the wrong type"
                );
                false
            }
        },
        Scenario::BoundParameter | Scenario::UnboundParameter => {
            if matches!(scenario, Scenario::BoundParameter) {
                let _old = inherited.parameters.0.insert(
                    FragmentBindingKey("limit".into()),
                    ArgumentValue::Number(Integer::from(3)),
                );
            }
            binder
                .remap_call_with_inputs(
                    &[],
                    call,
                    &inherited,
                    &[],
                    CallSite {
                        source: &id,
                        trace: &[],
                    },
                    ParameterCheck::Lenient,
                )
                .expect("lenient binding");
            call.arguments[0].value
                == if matches!(scenario, Scenario::BoundParameter) {
                    ArgumentValue::Number(Integer::from(3))
                } else {
                    original
                }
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
    let kit = Recorder::default();
    let service = cases::checker(kit.clone());
    let modules = cases::catalog(&[("filter", cases::PARAMETERIZED_FILTER)]);
    let root = |args: &str| {
        format!(
            "import keep from \"filter\"; let result=keep({args}); emit result subject file key(file);"
        )
    };
    let answer = service
        .check(cases::request(&root("wanted=\"node\""), &modules))
        .expect("a string argument binds");
    let Expression::Select(select) = &answer.linked.steps[0].expression else {
        panic!("expected a linked select");
    };
    let [Condition::Test(filter)] = select.filters.as_slice() else {
        panic!("expected exactly one filter");
    };
    let WrittenOperand::Text(value) = &filter.right else {
        panic!("the bound argument must be a string");
    };
    assert_eq!(value.as_ref(), "node");

    for (args, expected) in [
        ("", "missing scalar parameter `wanted`"),
        (
            "wanted=1",
            "parameter `wanted` has a value of the wrong type",
        ),
    ] {
        let Err(CheckError::Located { origin, error }) =
            service.check(cases::request(&root(args), &modules))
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
    let point = &thread.points["ryo_ryoql::fragment_binding::service::bind_arguments"];
    assert_eq!(point.calls, 3);
}
