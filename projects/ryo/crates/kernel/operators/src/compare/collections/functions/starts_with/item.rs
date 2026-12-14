//! The starts with comparison.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate};
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct StartsWithItem<'a, Owner>(pub(super) &'a Owner);
impl<Owner: OperationInstruments> FunctionsItem for StartsWithItem<'_, Owner> {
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
                    BoundPredicate::Prefix(BoundPrefix(<&[u8]>::from(right).into())),
                )))
            })
    }
}

use crate::compare::interface::BoundPredicateServicePort;
use crate::compare::types::BoundPrefix;
use crate::compare::types::PredicateOutcome;
impl BoundPredicateServicePort for BoundPrefix {
    fn test(&self, text: ryo_symbols::TextBytes<'_>) -> PredicateOutcome {
        if <&[u8]>::from(text).starts_with(&self.0) {
            PredicateOutcome::Holds
        } else {
            PredicateOutcome::Fails
        }
    }
}
