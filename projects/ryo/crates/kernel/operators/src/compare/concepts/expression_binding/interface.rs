//! Choose the predicate binder used while interpreting one expression.
use crate::compare::types::{BoundComparison, Function};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::lookup::types::TextBytes;

/// A kernel uses the configured comparator. File gates bind literals through their own selected functions.
pub(crate) trait ExpressionBindingServicePort {
    /// Bind the requested function once, retaining the authored name for cache identity.
    fn bind_expression(
        &self,
        function: Function,
        right: TextBytes<'_>,
    ) -> Result<BoundComparison, OperatorFault>;
}
