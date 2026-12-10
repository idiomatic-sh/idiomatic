//! A fragment's parameters are replaced by what its call binds them to, and a parameter nothing binds is refused.

use super::service::remap_operand;
use crate::binding::types::{Bindings, FragmentBindingKey};
use crate::linking::errors::LinkingError;
use crate::{ArgumentValue, WrittenOperand};
use crate::{QuerySourceId, QuerySpan, WrittenParameter};
use ryo_relations::Integer;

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
