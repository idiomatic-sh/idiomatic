//! Worker operations for traversal readers and reusable scratch.
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OrderedDfsArguments;
use crate::operator_catalog::types::SubtreeClassArguments;
use crate::operator_catalog::types::WorklistArguments;
use crate::prepare::types::BoundNode;
use crate::steps::types::SourceOrdinal;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Dispatch the traversal operators over the supplied physical inputs.
pub(crate) trait TraversalServicePort {
    /// Enumerate the live subtrees and their equivalence classes over already-opened readers.
    fn subtree_class<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &SubtreeClassArguments,
        input: &S::Reader<'_>,
        rest: Option<super::schema::SubtreeTables<'_, '_, S>>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables;
    /// Visit the ordered depth-first frontier over already-opened readers.
    fn ordered_dfs<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &OrderedDfsArguments,
        roots: &S::Reader<'_>,
        edges: &S::Reader<'_>,
    ) -> Result<(), OperatorFault>
    where
        S: Tables;
    /// Propagate changes through the lattice until its work queue is empty.
    fn worklist<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        arguments: &WorklistArguments,
        positions: [SourceOrdinal; 3],
        readers: [&S::Reader<'_>; 3],
    ) -> Result<(), OperatorFault>
    where
        S: Tables;
}
