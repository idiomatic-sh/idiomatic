//! Pascal text construction for query expressions.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{Function, LiteralText, ScalarText};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use heck::ToUpperCamelCase as _;
use instrumentation::Instruments as _;

/// Transform one spelling using the same Unicode-aware case rules as the source evaluator.
fn make(value: ScalarText<'_>) -> LiteralText {
    value.0.to_upper_camel_case().into()
}

/// The scalar implementation registered for this function.
pub(super) struct PascalItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for PascalItem<Owner> {
    const NAME: Function = Function::Pascal;
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault> {
        let FunctionInput::Write(operands, scratch) = input else {
            return Err(OperatorFault::WrongTest);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(write)).into(),
            || {
                let [value] = operands else {
                    return Err(OperatorFault::WrongBinding);
                };
                scratch.0 =
                    String::from(make(ScalarText(&String::from_utf8_lossy((*value).into()))))
                        .into_bytes();
                Ok(FunctionResult::Written)
            },
        )
    }
}
