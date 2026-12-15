//! The ends with comparison.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem, PredicateInput};
use crate::compare::types::{BoundBytes, BoundComparison, BoundPredicate, Function};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct EndsWithItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for EndsWithItem<Owner> {
    const NAME: Function = Function::EndsWith;
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault> {
        let FunctionInput::Bind(PredicateInput::Single(right)) = input else {
            return Err(OperatorFault::WrongBinding);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                Ok(FunctionResult::Bound(BoundComparison::from(
                    BoundPredicate::Suffix(BoundBytes(<&[u8]>::from(right).into())),
                )))
            },
        )
    }
}
