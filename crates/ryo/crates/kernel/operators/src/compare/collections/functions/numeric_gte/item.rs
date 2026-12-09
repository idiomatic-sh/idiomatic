//! The numeric gte comparison.
/// Parse the normalized numeric spelling accepted by the original expression evaluator.
pub(crate) fn number(text: ryo_symbols::TextBytes<'_>) -> Option<NumericValue> {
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

use super::super::interface::{FunctionOperation, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate, NumericValue};

/// The scalar implementation registered for this function.
pub(crate) struct NumericGreaterOrEqualItem;
impl FunctionsItem for NumericGreaterOrEqualItem {
    const NAME: crate::compare::types::Function =
        crate::compare::types::Function::NumericGreaterOrEqual;
    const OPERATION: FunctionOperation = FunctionOperation::Predicate(|right| {
        Ok(BoundComparison::from(BoundPredicate::Numeric(number(
            right,
        ))))
    });
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::NUMERIC_GTE;
}
