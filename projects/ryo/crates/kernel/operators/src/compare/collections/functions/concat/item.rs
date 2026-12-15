//! Concat text construction for query expressions.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::Function;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct ConcatItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for ConcatItem<Owner> {
    const NAME: Function = Function::Concat;
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault> {
        let FunctionInput::Write(operands, scratch) = input else {
            return Err(OperatorFault::WrongTest);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(write)).into(),
            || {
                scratch.0.clear();
                for part in operands {
                    scratch.0.extend_from_slice((*part).into());
                }
                Ok(FunctionResult::Written)
            },
        )
    }
}
