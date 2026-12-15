//! A node execution bound to the current rule, file and worker.

use super::types::{LentFile, LocalEmitRequest, MaterializedCut, NodeEvalContext};
use crate::scan::concepts::answers::types::AnswerPlace;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::file_visit::types::GroupWorkerState;
use crate::scan::concepts::outcomes::types::{PartialRead, RuleAnswer};
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use ryo_operators::PlanNodeId;
use ryo_table::{
    table::types::ByteSpan, worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Run one node while its worker buffers are exclusively borrowed.
pub(crate) trait RuleEvalServicePort<S: Tables> {
    /// Materialize an intermediate crossing and extend partial reads from lazy fills.
    fn evaluate_cut_step(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<Option<MaterializedCut<S::Table>>, FileRefusal>;

    /// Publish the current rule's local result while the operator frame is live.
    fn evaluate_local_emit(
        self,
        request: LocalEmitRequest<'_>,
    ) -> Result<RuleAnswer<S>, FileRefusal>;
}

/// Select the scoped execution type at scan construction. A worker must be
/// constructible for every provider loan and locator the scan can encounter.
pub(crate) trait NodeFactoryServicePort<S: Tables, I>: Sized {
    /// Syntax worker installed on the same runner that materializes deferred hits.
    type Prefix: ryo_operators::prefix::interface::PrefixServicePort;
    /// Borrow this runner's selected syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Resolve a crossing key in this worker's dictionary.
    fn find_word(
        &self,
        words: &ryo_symbols::intern::types::Dictionary,
        key: ryo_symbols::lookup::types::TextBytes<'_>,
    ) -> ryo_symbols::lookup::types::TextLookup;
    /// Iterate direct and embedded children with this worker’s selected lookup.
    fn child_rows<'a>(
        &self,
        tree: &'a ryo_tree::tree_read::types::FileColumns,
        parent: ryo_table::table::types::Position,
    ) -> impl Iterator<Item = ryo_table::table::types::Position> + 'a;
    /// Execution specialized to this provider, locator and borrow window.
    type Worker<'a, 'f, F, Loc>: RuleEvalServicePort<S>
        + NodeWorkerServicePort<'a, 'f, Self, S, F, Loc, I>
    where
        Self: 'a,
        S: 'a,
        I: 'f,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        'f: 'a;
}

/// Constructor for the worker selected by the injected factory.
pub(crate) trait NodeWorkerServicePort<'a, 'f, Factory, S: Tables, F: FactAccess, Loc, I> {
    /// Bind the current node's resources for exactly one execution.
    fn new(
        factory: &'a Factory,
        ctx: &'a NodeEvalContext<'a, S>,
        worker_group: &'a mut GroupWorkerState<S>,
        lent: &'a mut Option<LentFile<'f, F>>,
        locate: &'a mut Loc,
    ) -> Self;
}
