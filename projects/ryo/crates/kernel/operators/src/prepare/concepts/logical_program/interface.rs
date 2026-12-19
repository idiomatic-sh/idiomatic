//! Assemble borrowed logical graphs and retain their inputs across planning phases.
use crate::prepare::types::{
    BorrowedPlanLists, LogicalCapacity, LogicalNode, LogicalProgram, OwnedLogicalProgram,
    PlanInput, RuleOrdinal, SubjectScope,
};
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::{ColumnNumber, Shape};

/// Build and capture logical programs without retaining references to the caller's graph.
pub trait LogicalProgramServicePort {
    /// Pre-allocate storage for a logical program with known input, node, and emit counts.
    fn reserve_logical(&self, program: &mut LogicalProgram<'_>, capacity: LogicalCapacity);
    /// Register the shape supplied by a plan input.
    fn input<'p>(&self, program: &mut LogicalProgram<'p>, source: PlanInput<'p>, shape: Shape);
    /// Append one node and return its ordinal.
    ///
    /// # Panics
    /// Panics when the program exceeds the node identifier space.
    fn node<'p>(&self, program: &mut LogicalProgram<'p>, node: LogicalNode<'p>) -> PlanNodeId;
    /// Associate a rule with its emitted node and subject column.
    fn emit(
        &self,
        program: &mut LogicalProgram<'_>,
        rule: RuleOrdinal,
        node: PlanNodeId,
        column: ColumnNumber,
    );
    /// Set the admission rule for the requested node.
    ///
    /// # Panics
    /// Panics for a node that was never added to this program.
    fn subject(&self, program: &mut LogicalProgram<'_>, node: PlanNodeId, scope: SubjectScope);
    /// Snapshot a borrowed [`LogicalProgram`] into an [`OwnedLogicalProgram`] so the caller can drop
    /// or compact its backing `Plan` before running [`PrepareServicePort::prepare`](crate::prepare::interface::PrepareServicePort::prepare).
    #[must_use = "Borrow the captured graph when the original plan has been dropped."]
    fn capture_logical(&self, program: &LogicalProgram<'_>) -> OwnedLogicalProgram;
    /// Materialize borrowed per-node input slices referencing `owned` prior to [`Self::build_borrowed_logical`].
    #[must_use = "Pass the BorrowedPlanLists into build_borrowed_logical to construct a LogicalProgram."]
    fn borrow_owned_lists<'p>(&self, owned: &'p OwnedLogicalProgram) -> BorrowedPlanLists<'p>;
    /// Assemble a borrowed [`LogicalProgram`] backed by `owned` and `lists` without a closure.
    #[must_use = "Pass the borrowed LogicalProgram into PrepareServicePort::prepare."]
    fn build_borrowed_logical<'p>(
        &self,
        owned: &'p OwnedLogicalProgram,
        lists: &'p BorrowedPlanLists<'p>,
    ) -> LogicalProgram<'p>;
}
