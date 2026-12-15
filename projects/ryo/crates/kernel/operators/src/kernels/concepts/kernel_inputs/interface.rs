//! Open inputs and synchronize the primary row count.
use crate::kernels::concepts::execute::schema::KernelProgress;
use crate::kernels::concepts::execute::schema::KernelState;
use crate::operator_catalog::errors::OperatorFault;
use crate::steps::types::PlanNodeId;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Open inputs and synchronize the primary row count.
pub(in crate::kernels) trait KernelInputsServicePort<'frame, Store: Tables + 'frame, I: Instruments>
{
    /// Consume the frame's open primary reader exactly once.
    fn take_primary(&mut self) -> Result<Store::Reader<'frame>, OperatorFault>;
    /// Open an already-materialized or non-node input `(owner, ordinal)` into `slot`.
    fn pull_ready<'t>(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t OnceCell<Store::Table>,
    ) -> Result<Store::Reader<'t>, OperatorFault>
    where
        Store: 't;
    /// Pull all `0..handles.len()` already-materialized inputs of `owner` into `handles`.
    fn pull_all<'t>(
        &mut self,
        owner: PlanNodeId,
        handles: &'t [OnceCell<Store::Table>],
    ) -> Result<Vec<Store::Reader<'t>>, OperatorFault>
    where
        Store: 't;
    /// Ensure `run.primary_reader` is open and counted for `(owner, ordinal)`, or request its node.
    fn ensure_primary(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<Option<PlanNodeId>, OperatorFault>;
    /// Ensure a non-empty primary input, returning `Some(NeedNode | Done)` if suspended or empty.
    fn ensure_nonempty_primary(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        state: &mut KernelState<'_, Store, I::Start>,
    ) -> Result<Option<KernelProgress>, OperatorFault>;
    /// Close any open antijoin probe span stored in `state`.
    fn leave_probe(&mut self, state: &mut KernelState<'_, Store, I::Start>);
}
