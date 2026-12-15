//! The float text gte comparison.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem, PredicateInput};
use crate::compare::types::{BoundComparison, BoundFinite, BoundPredicate, Function, NumericValue};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments as _;
use ryo_symbols::lookup::types::TextBytes;
/// Parse trimmed finite floating-point text, rejecting infinities and NaNs.
fn number(text: TextBytes<'_>) -> Option<NumericValue> {
    let Ok(value) = std::str::from_utf8(text.into()) else {
        return None;
    };
    let Ok(number) = value.trim().parse::<f64>() else {
        return None;
    };
    number.is_finite().then_some(NumericValue(number))
}

/// The scalar implementation registered for this function.
pub(super) struct FloatTextGreaterOrEqualItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for FloatTextGreaterOrEqualItem<Owner> {
    const NAME: Function = Function::FloatTextGreaterOrEqual;
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault> {
        let FunctionInput::Bind(PredicateInput::Single(right)) = input else {
            return Err(OperatorFault::WrongBinding);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                Ok(FunctionResult::Bound(BoundComparison::from(
                    BoundPredicate::Finite(BoundFinite::from(right)),
                )))
            },
        )
    }
}

impl From<TextBytes<'_>> for BoundFinite {
    fn from(text: TextBytes<'_>) -> Self {
        Self(number(text))
    }
}
