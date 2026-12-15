//! Snake text construction for query expressions.
use heck::ToSnakeCase as _;
/// Transform one spelling using the same Unicode-aware case rules as the source evaluator.
pub(super) fn make(
    value: crate::compare::types::ScalarText<'_>,
) -> crate::compare::types::LiteralText {
    value.0.to_snake_case().into()
}

use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct SnakeItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for SnakeItem<Owner> {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::Snake;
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
                let [value] = operands else {
                    return Err(crate::operator_catalog::errors::OperatorFault::WrongBinding);
                };
                scratch.0 = String::from(make(crate::compare::types::ScalarText(
                    &String::from_utf8_lossy((*value).into()),
                )))
                .into_bytes();
                Ok(FunctionResult::Written)
            },
        )
    }
}
