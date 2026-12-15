//! Camel text construction for query expressions.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{Function, LiteralText, ScalarText};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use heck::ToLowerCamelCase as _;
use instrumentation::Instruments as _;

/// Transform one spelling using the same Unicode-aware case rules as the source evaluator.
fn make(value: ScalarText<'_>) -> LiteralText {
    value.0.to_lower_camel_case().into()
}

/// The scalar implementation registered for this function.
pub(super) struct CamelItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for CamelItem<Owner> {
    const NAME: Function = Function::Camel;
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
