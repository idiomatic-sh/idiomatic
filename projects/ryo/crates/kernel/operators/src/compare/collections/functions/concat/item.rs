//! Concat text construction for query expressions.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct ConcatItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for ConcatItem<Owner> {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::Concat;
    fn apply(
        &self,
        input: FunctionInput<'_>,
    ) -> Result<FunctionResult, crate::operator_catalog::errors::OperatorFault> {
        let FunctionInput::Write(operands, scratch) = input else {
            return Err(crate::operator_catalog::errors::OperatorFault::WrongTest);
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
