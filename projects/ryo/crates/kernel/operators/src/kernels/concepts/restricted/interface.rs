//! Evaluate keyed producer plans on the current file.
use crate::kernels::concepts::execute::schema::AntiPhase;
use crate::kernels::concepts::keyed::schema::{PendingAnti, PendingAntiStack, RestrictedTarget};
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::BoundNode;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Execute restricted producers using the bound worker's table store.
pub trait RestrictedServicePort<S: Tables> {
    /// Complete one nested antijoin probe step and return the next `AntiPhase`.
    ///
    /// # Errors
    /// Fails if the left input or source shapes are missing or gathering keys fails.
    fn apply_anti_probe<'r>(
        &mut self,
        target: RestrictedTarget<'r, S>,
        inner_args: &'r AntijoinArguments,
        stack: &mut PendingAntiStack<PendingAnti<'r, S>>,
    ) -> Result<AntiPhase<'r, S>, OperatorFault>;
    /// Materialize a fresh empty temporary table with `shape` for `id` without touching memo slots.
    ///
    /// # Errors
    /// Fails if the temporary writer cannot be prepared for the requested shape.
    fn empty_table_of(&mut self, id: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault>;
    /// Complete one popped antijoin frame against the bound right input,
    /// releasing the frame's restricted left table and counting the producer node.
    ///
    /// # Errors
    /// Propagates any fault from completing the restricted antijoin.
    fn unwind_anti_frame(&mut self, frame: PendingAnti<'_, S>) -> Result<S::Table, OperatorFault>;
    /// Complete a restricted union probe and transition into unwind.
    ///
    /// # Errors
    /// Fails if inputs or shapes are missing, the column mapping is invalid,
    /// or gathering or combining the restricted rows fails.
    fn apply_union_probe<'r>(
        &mut self,
        target: RestrictedTarget<'r, S>,
        mapping: &[ColumnNumber],
    ) -> Result<AntiPhase<'r, S>, OperatorFault>;
    /// Complete a restricted antijoin using the supplied file-domain proof.
    ///
    /// # Errors
    /// Fails if the right input or source shapes are missing, the output writer
    /// cannot be prepared, or the antijoin fails.
    fn finish_restricted_anti(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
        domain: FileDomain,
    ) -> Result<S::Table, OperatorFault>;
}
