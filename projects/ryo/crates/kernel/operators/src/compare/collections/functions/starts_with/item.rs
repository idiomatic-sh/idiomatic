//! The starts with comparison.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{BoundBytes, BoundComparison, BoundPredicate};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct StartsWithItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for StartsWithItem<Owner> {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::StartsWith;
    fn apply(
        &self,
        input: FunctionInput<'_>,
    ) -> Result<FunctionResult, crate::operator_catalog::errors::OperatorFault> {
        let FunctionInput::Bind(super::super::interface::PredicateInput::Single(right)) = input
        else {
            return Err(crate::operator_catalog::errors::OperatorFault::WrongBinding);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                Ok(FunctionResult::Bound(BoundComparison::from(
                    BoundPredicate::Prefix(BoundBytes(<&[u8]>::from(right).into())),
                )))
            },
        )
    }
}
