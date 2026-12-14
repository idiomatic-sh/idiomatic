//! The integer successor comparison.
/// Read the signed decimal integer spelling used by the original successor test.
fn integer(text: ryo_symbols::TextBytes<'_>) -> Option<SuccessorInteger> {
    let Ok(value) = std::str::from_utf8(text.into()) else {
        return None;
    };
    let mut normalized;
    let spelling = if value.contains('_') {
        normalized = value.to_owned();
        normalized.retain(|letter| letter != '_');
        normalized.as_str()
    } else {
        value
    };
    let Ok(number) = spelling.parse() else {
        return None;
    };
    Some(SuccessorInteger(number))
}
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate, SuccessorInteger};
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct IntegerSuccessorItem<'a, Owner>(pub(super) &'a Owner);
impl<Owner: OperationInstruments> FunctionsItem for IntegerSuccessorItem<'_, Owner> {
    fn apply(
        &self,
        input: FunctionInput<'_>,
    ) -> Result<FunctionResult, crate::operator_catalog::errors::OperatorFault> {
        let FunctionInput::Bind(super::super::interface::PredicateInput::Single(right)) = input
        else {
            return Err(crate::operator_catalog::errors::OperatorFault::WrongBinding);
        };
        self.0
            .operation_observer()
            .measure(concat!(module_path!(), "::bind").into(), || {
                Ok(FunctionResult::Bound(BoundComparison::from(
                    BoundPredicate::Successor(integer(right)),
                )))
            })
    }
}

use crate::compare::interface::BoundPredicateServicePort;
use crate::compare::types::PredicateOutcome;
impl BoundPredicateServicePort for Option<SuccessorInteger> {
    fn test(&self, text: ryo_symbols::TextBytes<'_>) -> PredicateOutcome {
        if matches!((integer(text).and_then(|number| number.0.checked_add(1)), self), (Some(left), Some(next)) if left == next.0)
        {
            PredicateOutcome::Holds
        } else {
            PredicateOutcome::Fails
        }
    }
}
