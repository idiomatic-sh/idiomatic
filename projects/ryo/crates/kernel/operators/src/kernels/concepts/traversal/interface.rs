//! One-shot traversal over readers selected by the pull plan.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;

/// A traversal consumes its reader set and publishes at most once.
pub(crate) trait TraversalServicePort {
    /// Run the prepared traversal or reject an unrelated node before accessing its inputs.
    fn traverse(self, node: &BoundNode) -> Result<(), OperatorFault>;
}
