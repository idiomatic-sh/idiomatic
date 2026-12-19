//! Choose the predicate binder used while interpreting one expression.
use crate::compare::types::{BoundComparison, Function, PredicateOutcome};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::lookup::types::TextBytes;

/// A kernel uses the configured comparator. File gates bind literals through their own selected functions.
pub trait ExpressionBindingServicePort {
    /// Bind the requested function once, retaining the authored name for cache identity.
    ///
    /// # Errors
    /// Returns the binding fault for unsupported functions or invalid patterns.
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
    /// Evaluate a compiled comparison without binding the pattern again.
    #[must_use = "the verdict determines whether the row is retained"]
    fn evaluate_bound(&self, comparison: &BoundComparison, text: TextBytes<'_>)
    -> PredicateOutcome;
}
