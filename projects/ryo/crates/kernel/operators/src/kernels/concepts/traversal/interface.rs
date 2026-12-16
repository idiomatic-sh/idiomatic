//! Worker operations for traversal readers and reusable scratch.
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderedDfsArguments;
use crate::operator_catalog::types::SubtreeClassArguments;
use crate::operator_catalog::types::WorklistArguments;
use crate::prepare::types::BoundNode;
use crate::steps::types::SourceOrdinal;
/// Dispatch the traversal operators over the supplied physical inputs.
pub(crate) trait TraversalServicePort {
    /// Enumerate the live subtrees and their equivalence classes over already-opened readers.
    fn subtree_class(
        &mut self,
        node: &BoundNode,
        arguments: &SubtreeClassArguments,
    ) -> Result<(), OperatorFault>;
    /// Visit the ordered depth-first frontier over already-opened readers.
    fn ordered_dfs(
        &mut self,
        node: &BoundNode,
        arguments: &OrderedDfsArguments,
    ) -> Result<(), OperatorFault>;
    /// Propagate changes through the lattice until its work queue is empty.
    fn worklist(
        &mut self,
        node: &BoundNode,
        arguments: &WorklistArguments,
        positions: [SourceOrdinal; 3],
    ) -> Result<(), OperatorFault>;
}
