//! A node execution bound to the current rule, file and worker.
use super::types::{LentFile, LocalEmitRequest, MaterializedCut, NodeEvalContext};
use crate::answers::interface::AnswersServicePort;
use crate::answers::types::AnswerPlace;
use crate::completeness::interface::CompletenessServicePort;
use crate::file_visit::types::GroupWorkerState;
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileBytes;
use crate::scan::types::PartialRead;
use crate::scan::types::RuleAnswer;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::table::types::{ByteSpan, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::types::FileColumns;

/// Run one node while its worker buffers are exclusively borrowed.
pub trait RuleEvalServicePort<S: Tables> {
    /// Materialize an intermediate crossing and extend partial reads from lazy fills.
    ///
    /// # Errors
    /// Returns a refusal if the operator cannot evaluate or materialize the crossing.
    fn evaluate_cut_step(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<Option<MaterializedCut<S::Table>>, FileRefusal>;

    /// Publish the current rule's local result while the operator frame is live.
    ///
    /// # Errors
    /// Returns a refusal if evaluation or publication of the local answer fails.
    fn evaluate_local_emit(
        self,
        request: LocalEmitRequest<'_>,
    ) -> Result<RuleAnswer<S>, FileRefusal>;
}

/// Select the scoped execution type at scan construction. A worker must be
/// constructible for every provider loan and locator the scan can encounter.
pub trait NodeFactoryServicePort<S: Tables, I>: Sized {
    /// Coverage policy shared by direct and restricted execution.
    type Classifier: CompletenessServicePort;
    /// The same answer policy is shared by computed and certified rows.
    type Publisher: AnswersServicePort;
    /// Borrow the worker's preselected publisher.
    fn publisher(&self) -> &Self::Publisher;
    /// Classify declared partials with the same policy as lazy fills.
    fn classifier(&self) -> &Self::Classifier;
    /// Resolve a crossing key in this worker's dictionary.
    fn find_word(&self, words: &Dictionary, key: TextBytes<'_>) -> TextLookup;
    /// Iterate direct and embedded children with this worker’s selected lookup.
    fn child_rows<'a>(
        &self,
        tree: &'a FileColumns,
        parent: Position,
    ) -> impl Iterator<Item = Position> + 'a;
    /// Execution specialized to this provider, locator and borrow window.
    type Worker<'a, 'f, F, Loc, Exec: RunServicePort<S> + 'a>: RuleEvalServicePort<S>
        + NodeWorkerServicePort<'a, 'f, Self, S, F, Loc, I, Exec>
    where
        Self: 'a,
        S: 'a,
        I: 'f,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        'f: 'a;
}

/// Constructor for the worker selected by the injected factory.
pub trait NodeWorkerServicePort<
    'a,
    'f,
    Factory,
    S: Tables,
    F: FactAccess,
    Loc,
    I,
    Exec: RunServicePort<S>,
>
{
    /// Bind the current node's resources for exactly one execution.
    fn new(
        factory: &'a Factory,
        ctx: &'a NodeEvalContext<'a, S>,
        worker_group: &'a mut GroupWorkerState<S, Exec>,
        lent: &'a mut Option<LentFile<'f, F>>,
        locate: &'a mut Loc,
    ) -> Self;
}
