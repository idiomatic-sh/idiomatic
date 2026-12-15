//! The numeric gte comparison.
use super::super::interface::{FunctionInput, FunctionResult, FunctionsItem, PredicateInput};
use crate::compare::types::{
    BoundComparison, BoundNumeric, BoundPredicate, Function, NumericValue,
};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments as _;
use ryo_symbols::lookup::types::TextBytes;
/// Parse the normalized numeric spelling accepted by the original expression evaluator.
fn number(text: TextBytes<'_>) -> Option<NumericValue> {
    let Ok(value) = std::str::from_utf8(text.into()) else {
        return None;
    };
    let mut normalized;
    let spelling = if value.contains('_') {
        normalized = value.to_owned();
        normalized.retain(|letter| letter != '_');
        normalized.as_str()
    } else {
        value
    };
    let Ok(number) = spelling.parse() else {
        return None;
    };
    Some(NumericValue(number))
}

/// The scalar implementation registered for this function.
pub(super) struct NumericGreaterOrEqualItem<Owner>(pub(super) Owner);
impl<Owner: ObservationServicePort> FunctionsItem for NumericGreaterOrEqualItem<Owner> {
    const NAME: Function = Function::NumericGreaterOrEqual;
    fn apply(&self, input: FunctionInput<'_>) -> Result<FunctionResult, OperatorFault> {
        let FunctionInput::Bind(PredicateInput::Single(right)) = input else {
            return Err(OperatorFault::WrongBinding);
        };
        self.0.operation_observer().measure(
            concat!(module_path!(), stringify!(::), stringify!(bind)).into(),
            || {
                Ok(FunctionResult::Bound(BoundComparison::from(
                    BoundPredicate::Numeric(BoundNumeric::from(right)),
                )))
            },
        )
    }
}

impl From<TextBytes<'_>> for BoundNumeric {
    fn from(text: TextBytes<'_>) -> Self {
        Self(number(text))
    }
}
