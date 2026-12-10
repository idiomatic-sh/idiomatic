//! The `expression_types` concept's interface.

use crate::domain::expression_types::types::Resolution;
use crate::domain::nodes::types::Node;

/// The `expression_types` concept interface.
pub(crate) trait ExpressionTypes {
    /// Combine branch results while preserving known subtype relationships.
    fn union(&self, left: Resolution, right: Resolution) -> Resolution;

    /// Infer a result for the supported binary operations.
    fn binary(&self, op: Node, left: &Resolution, right: &Resolution) -> Resolution;
}
