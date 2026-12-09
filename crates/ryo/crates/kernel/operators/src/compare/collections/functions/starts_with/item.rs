//! The starts with comparison.
/// Test an arbitrary byte spelling for its exact prefix.
pub(crate) fn holds(
    value: ryo_symbols::TextBytes<'_>,
    pattern: &crate::compare::types::BoundBytes,
) -> crate::compare::types::PredicateOutcome {
    if <&[u8]>::from(value).starts_with(&pattern.0) {
        crate::compare::types::PredicateOutcome::Holds
    } else {
        crate::compare::types::PredicateOutcome::Fails
    }
}

use super::super::interface::{FunctionOperation, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate};

/// The scalar implementation registered for this function.
pub(crate) struct StartsWithItem;
impl FunctionsItem for StartsWithItem {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::StartsWith;
    const OPERATION: FunctionOperation = FunctionOperation::Predicate(|right| {
        Ok(BoundComparison::from(BoundPredicate::Prefix(
            crate::compare::types::BoundBytes(<&[u8]>::from(right).into()),
        )))
    });
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::STARTS_WITH;
}
