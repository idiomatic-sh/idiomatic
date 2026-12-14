//! The numeric gte comparison.
/// Parse the normalized numeric spelling accepted by the original expression evaluator.
fn number(text: ryo_symbols::TextBytes<'_>) -> Option<NumericValue> {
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
    Some(NumericValue(number))
}

use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate, NumericValue};
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct NumericGreaterOrEqualItem<'a, Owner>(pub(super) &'a Owner);
impl<Owner: OperationInstruments> FunctionsItem for NumericGreaterOrEqualItem<'_, Owner> {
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
                    BoundPredicate::Numeric(BoundNumeric(number(right))),
                )))
            })
    }
}

use crate::compare::interface::BoundPredicateServicePort;
use crate::compare::types::BoundNumeric;
use crate::compare::types::PredicateOutcome;
impl BoundPredicateServicePort for BoundNumeric {
    fn test(&self, text: ryo_symbols::TextBytes<'_>) -> PredicateOutcome {
        if matches!((number(text), self.0), (Some(left), Some(right)) if left >= right) {
            PredicateOutcome::Holds
        } else {
            PredicateOutcome::Fails
        }
    }
}
