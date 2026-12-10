//! The integer successor comparison.
/// Read the signed decimal integer spelling used by the original successor test.
pub(crate) fn integer(text: ryo_symbols::TextBytes<'_>) -> Option<SuccessorInteger> {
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
    Some(SuccessorInteger(number))
}
/// The right operand must be one greater without overflow.
pub(crate) fn holds(
    value: ryo_symbols::TextBytes<'_>,
    right: Option<SuccessorInteger>,
) -> crate::compare::types::PredicateOutcome {
    if matches!((integer(value).and_then(|number| number.0.checked_add(1)),right),(Some(left),Some(next)) if left==next.0)
    {
        crate::compare::types::PredicateOutcome::Holds
    } else {
        crate::compare::types::PredicateOutcome::Fails
    }
}

use super::super::interface::{FunctionOperation, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate, SuccessorInteger};

/// The scalar implementation registered for this function.
pub(crate) struct IntegerSuccessorItem;
impl FunctionsItem for IntegerSuccessorItem {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::IntegerSuccessor;
    const OPERATION: FunctionOperation = FunctionOperation::Predicate(|right| {
        Ok(BoundComparison::from(BoundPredicate::Successor(integer(
            right,
        ))))
    });
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::INTEGER_SUCCESSOR;
}
