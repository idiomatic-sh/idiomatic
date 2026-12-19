//! Node evaluation contract and single-node execution handle trait.
use super::types::{CutStep, LentFileLoan, LocalEmitTarget, NodeEvalContext};
use crate::answers::interface::AnswersServicePort;
use crate::answers::types::AnswerPlace;
use crate::completeness::interface::CompletenessServicePort;
use crate::file_visit::types::GroupWorkerState;
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileBytes, PartialRead, RuleAnswer};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextLookup};
use ryo_table::table::types::{ByteSpan, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::FileColumns;

/// Select the scoped node evaluator at scan construction. A worker must be
/// constructible for every provider loan and locator the scan can encounter.
pub trait RuleEvalServicePort<S, I>: Sized
where
    S: Tables,
{
    /// Coverage policy shared by direct and restricted execution.
    type Classifier: CompletenessServicePort;
    /// The same answer policy is shared by computed and certified rows.
    type Publisher: AnswersServicePort;
    /// Tree lookup resolving parser-decoded token spellings for certified publication.
    type TreeLookup: TreeLookupServicePort;
    /// Borrow the worker's preselected publisher.
    fn publisher(&self) -> &Self::Publisher;
    /// Borrow the worker's preselected tree lookup.
    fn tree_lookup(&self) -> &Self::TreeLookup;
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
    /// Execution specialized to this provider, locator, and borrow window.
    type Worker<'a, 'f, F, Loc, Exec>: NodeEvalServicePort<S>
        + From<(
            &'a Self,
            &'a NodeEvalContext<'a, S, S::Table>,
            &'a mut GroupWorkerState<S, Exec>,
            &'a mut LentFileLoan<'f, F>,
            &'a mut Loc,
        )>
    where
        Self: 'a,
        S: 'a,
        I: 'f,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        Exec: RunServicePort<S> + 'a,
        'f: 'a;
}

/// Run one node while its worker buffers are exclusively borrowed.
pub trait NodeEvalServicePort<S>
where
    S: Tables,
{
    /// Materialize an intermediate crossing and extend partial reads from lazy fills.
    ///
    /// # Errors
    /// Returns a refusal if the operator cannot evaluate or materialize the crossing.
    fn evaluate_cut_step(
        self,
        node: PlanNodeId,
        partials: &mut Vec<PartialRead>,
    ) -> Result<CutStep<S::Table>, FileRefusal>;

    /// Publish the current rule's local result while the operator frame is live.
    ///
    /// # Errors
    /// Returns a refusal if evaluation or publication of the local answer fails.
    fn evaluate_local_emit(
        self,
        target: LocalEmitTarget<'_>,
        partials: Vec<PartialRead>,
    ) -> Result<RuleAnswer<S::Answers>, FileRefusal>;
}
