//! Evaluate keyed producer plans on the current file.
use crate::kernels::concepts::execute::schema::AntiPhase;
use crate::kernels::concepts::keyed::schema::{PendingAnti, RestrictedTarget};
use crate::operands::types::FileDomain;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::BoundNode;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Execute restricted producers using the bound worker's table store.
pub(crate) trait RestrictedServicePort<S: Tables> {
    /// Complete one nested antijoin probe step and return the next `AntiPhase`.
    fn apply_anti_probe<'r>(
        &mut self,
        target: RestrictedTarget<'r, S>,
        inner_args: &'r AntijoinArguments,
        stack: &mut Vec<PendingAnti<'r, S>>,
    ) -> Result<AntiPhase<'r, S>, OperatorFault>;
    /// Materialize a fresh empty temporary table with `shape` for `id` without touching memo slots.
    fn empty_table_of(&mut self, id: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault>;
    /// Complete one popped antijoin frame against the bound right input,
    /// releasing the frame's restricted left table and counting the producer node.
    fn unwind_anti_frame(&mut self, frame: PendingAnti<'_, S>) -> Result<S::Table, OperatorFault>;
    /// Complete a restricted union probe and transition into unwind.
    fn apply_union_probe<'r>(
        &mut self,
        target: RestrictedTarget<'r, S>,
        mapping: &[ColumnNumber],
    ) -> Result<AntiPhase<'r, S>, OperatorFault>;
    /// Complete a restricted antijoin using the supplied file-domain proof.
    fn finish_restricted_anti(
        &mut self,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
        domain: FileDomain,
    ) -> Result<S::Table, OperatorFault>;
}
