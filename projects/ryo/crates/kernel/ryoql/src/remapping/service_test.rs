//! A fragment's parameters are replaced by what its call binds them to, and a parameter nothing binds is refused.

use super::service::remap_operand;
use crate::binding::types::{Bindings, FragmentBindingKey};
use crate::linking::errors::LinkingError;
use crate::{ArgumentValue, WrittenOperand};
use crate::{QuerySourceId, QuerySpan, WrittenParameter};
use ryo_relations::cells::types::Integer;

/// What a row asks of the service.
#[derive(Clone, Copy)]
enum Scenario {
    /// An operand reads a parameter the call binds.
    Bound,
    /// An operand reads a parameter the call does not bind.
    Unbound,
}

type Value = ();
type Failure = LinkingError;
/// What a row asks of the service.
type Input = Scenario;

fn fixture_span() -> QuerySpan {
    crate::cases::span(3, 11)
}

fn subject(scenario: Input) -> Result<Value, Failure> {
    let mut bindings = Bindings::default();
    if matches!(scenario, Scenario::Bound) {
        let _previous = bindings.0.insert(
            FragmentBindingKey("limit".into()),
            ArgumentValue::Number(Integer::from(3)),
        );
    }
    let mut operand = WrittenOperand::Parameter(WrittenParameter::from(String::from("limit")));
    remap_operand(
        &mut operand,
        &bindings,
        fixture_span(),
        &QuerySourceId::from(crate::QueryView::from("module")),
        &[],
    )
}

#[test]
fn a_bound_parameter_operand_is_remapped() {
    assert_eq!(
        subject(Scenario::Bound).expect("original case succeeds"),
        ()
    );
}

#[test]
fn an_unbound_parameter_operand_is_refused_at_its_filter() {
    let error = &subject(Scenario::Unbound).expect_err("original case is refused");
    assert!(matches!(error, LinkingError::Located { origin, .. } if origin.span == fixture_span()));
}

#[test]
fn one_fragment_select_records_one_remap_with_the_bound_literal() {
    use crate::{
        Check as _, Condition, Expression,
        cases::{catalog, checker, request},
    };
    let kit = instrumentation::recording::Recorder::default();
    let modules = catalog(&[("filter", crate::cases::PARAMETERIZED_FILTER)]);
    let root = "import keep from \"filter\"; let result=keep(wanted=\"node\"); emit result subject file key(file);";
    let query = checker(kit.clone())
        .check(request(root, &modules))
        .expect("bound fragment");
    let Expression::Select(select) = &query.linked.steps[0].expression else {
        panic!("expected expanded select")
    };
    let [Condition::Test(filter)] = select.filters.as_slice() else {
        panic!("one condition")
    };
    let WrittenOperand::Text(literal) = &filter.right else {
        panic!("substitution must resolve the parameter")
    };
    assert_eq!(crate::program::service::spelling(literal), "node");
    let snapshot = kit.snapshot().expect("balanced remap");
    let thread = &snapshot.threads[&std::thread::current().id()];
    let point = &thread.points["ryo_ryoql::remapping::service::remap_select"];
    assert_eq!(point.calls, 1);
}
