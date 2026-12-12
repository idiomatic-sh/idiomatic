//! The matches comparison.
use crate::operator_catalog::errors::OperatorFault;
use regex::bytes::Regex;
/// Compile a byte regex once, retaining the authored expression and compiler reason on refusal.
pub(crate) fn bind(pattern: crate::compare::types::ScalarText<'_>) -> Result<Regex, OperatorFault> {
    Regex::new(pattern.0).map_err(|error| {
        OperatorFault::InvalidPattern(Box::new(
            crate::operator_catalog::errors::InvalidPatternFault {
                pattern: pattern.0.to_owned().into(),
                reason: error.to_string().into(),
            },
        ))
    })
}

use super::super::interface::{FunctionOperation, FunctionsItem};
use crate::compare::types::{BoundComparison, BoundPredicate};

/// The scalar implementation registered for this function.
pub(crate) struct MatchesItem;
impl FunctionsItem for MatchesItem {
    const NAME: crate::compare::types::Function = crate::compare::types::Function::Matches;
    const OPERATION: FunctionOperation = FunctionOperation::Predicate(|right| {
        bind(crate::compare::types::ScalarText(&String::from_utf8_lossy(
            right.into(),
        )))
        .map(BoundPredicate::Regex)
        .map(BoundComparison::from)
    });
    const POINT: crate::run::types::OperatorsPoint = crate::compare::constants::MATCHES;
}
