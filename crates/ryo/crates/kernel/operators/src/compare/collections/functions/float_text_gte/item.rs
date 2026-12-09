//! The float text gte comparison.
/// Parse trimmed finite floating-point text, rejecting infinities and NaNs.
pub(crate) fn number(text: ryo_symbols::TextBytes<'_>) -> Option<NumericValue> {
    let Ok(value) = std::str::from_utf8(text.into()) else {
        return None;
    };
    let Ok(number) = value.trim().parse::<f64>() else {
        return None;
    };
    number.is_finite().then_some(NumericValue(number))
}

use super::super::interface::{FunctionOperation, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate, NumericValue};

/// The scalar implementation registered for this function.
pub(crate) struct FloatTextGreaterOrEqualItem;
impl FunctionsItem for FloatTextGreaterOrEqualItem {
    const NAME: crate::compare::types::Function =
        crate::compare::types::Function::FloatTextGreaterOrEqual;
    const OPERATION: FunctionOperation = FunctionOperation::Predicate(|right| {
        Ok(BoundComparison::from(BoundPredicate::Finite(number(right))))
    });
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::FLOAT_TEXT_GTE;
}
