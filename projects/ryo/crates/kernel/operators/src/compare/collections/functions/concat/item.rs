//! Concat text construction for query expressions.
/// Join the original bytes of all operands in the worker's reused scratch.
pub(super) fn make<'a>(
    parts: impl Iterator<Item = ryo_symbols::lookup::types::TextBytes<'a>>,
    scratch: &mut crate::compare::types::MadeText,
) {
    scratch.0.clear();
    for part in parts {
        scratch.0.extend_from_slice(part.into());
    }
}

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
                make(operands.iter().copied(), scratch);
                Ok(FunctionResult::Written)
            },
        )
    }
}
