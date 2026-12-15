//! The float text gte comparison.
/// Parse trimmed finite floating-point text, rejecting infinities and NaNs.
fn number(text: ryo_symbols::lookup::types::TextBytes<'_>) -> Option<NumericValue> {
    let Ok(value) = std::str::from_utf8(text.into()) else {
        return None;
    };
    let Ok(number) = value.trim().parse::<f64>() else {
        return None;
    };
    number.is_finite().then_some(NumericValue(number))
}

use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate, NumericValue};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use instrumentation::Instruments as _;

/// The scalar implementation registered for this function.
pub(super) struct FloatTextGreaterOrEqualItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for FloatTextGreaterOrEqualItem<Owner> {
    const NAME: crate::compare::types::Function =
        crate::compare::types::Function::FloatTextGreaterOrEqual;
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
                    BoundPredicate::Finite(BoundFinite::from(right)),
                )))
            },
        )
    }
}

use crate::compare::types::BoundFinite;
impl From<ryo_symbols::lookup::types::TextBytes<'_>> for BoundFinite {
    fn from(text: ryo_symbols::lookup::types::TextBytes<'_>) -> Self {
        Self(number(text))
    }
}
