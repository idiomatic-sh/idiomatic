//! Bind a worker store to one physical or logical output.
use crate::frame_owner::types::FrameLoan;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::worker_output::interface::WorkerOutputServicePort;
use crate::run::types::FileBuffers;
use crate::run::types::{PreparedShapeId, WriterSlot};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select how the worker opens prepared outputs throughout a request.
pub trait WritersServicePort {
    /// Recorder installed once for the worker.
    type Kit: Instruments;
    /// Attribute publication to the same worker across consecutive store loans.
    fn observer(&self) -> &Self::Kit;
    /// Bind this worker's preparation policy to one store and its retained shapes.
    type Session<'a, S>: WriterSessionServicePort<S>
        + From<(&'a Self, FrameLoan<&'a mut FileBuffers<S>>)>
        + 'a
    where
        Self: 'a,
        S: Tables + 'a;
    /// Bind this worker's preparation policy to one store and an already-opened source reader.
    type Gather<'a, 'r, S>: WriterGatherServicePort<S>
        + From<(
            &'a Self,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a S::Reader<'r>,
        )> + 'a
    where
        Self: 'a,
        S: Tables + 'a + 'r,
        'r: 'a;
    /// Each writer borrows the selected policy, active store and prepared shape until publication.
    type Writer<'a, S>: WorkerOutputServicePort<Table = S::Table>
        + From<(&'a Self, &'a mut S, &'a S::Prepared, RowCount)>
        + 'a
    where
        Self: 'a,
        S: Tables + 'a;
}

/// Open prepared outputs and gather into temporaries during one exclusive worker loan.
pub trait WriterSessionServicePort<S: Tables> {
    /// Open the store writer for a bound node's output columns.
    ///
    /// # Errors
    /// Return a missing-slot fault when the node has no prepared output.
    fn writer(self, node: PlanNodeId, room: RowCount) -> Result<S::Writer, OperatorFault>;
    /// Open a physical writer with the deduplicated cached representation of this plan's input or output.
    ///
    /// # Errors
    /// Return a missing-slot fault when the cached shape cannot be resolved.
    fn temporary_writer(
        &mut self,
        slot: WriterSlot,
        shape: &Shape,
        room: RowCount,
    ) -> Result<S::Writer, OperatorFault>;
    /// Supply a correctly shaped empty input and reclaim it after the consuming kernel returns.
    ///
    /// # Errors
    /// Propagate an output preparation fault.
    fn empty_source(&mut self, node: PlanNodeId, shape: &Shape) -> Result<S::Table, OperatorFault>;
    /// Resolve the output slot for a source or node writer, preparing each canonical shape only once.
    fn ensure_output_slot(&mut self, writer: WriterSlot, shape: &Shape) -> PreparedShapeId;
    /// Resolve a previously prepared output for lazy publication.
    ///
    /// # Errors
    /// Return a missing-slot fault when the node has no prepared output.
    fn prepared_shape(&self, node: PlanNodeId) -> Result<PreparedShapeId, OperatorFault>;
}

/// Gather rows from a reader bound at session construction into a temporary table.
pub trait WriterGatherServicePort<S: Tables> {
    /// Gather from the bound reader in key order, preserving source order within each key.
    ///
    /// # Errors
    /// Report invalid projection width or a missing prepared shape.
    fn gather_keys(
        &mut self,
        shape: &Shape,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<S::Table, OperatorFault>;
    /// Gather a filtered input matching `keys` in original source row order, optionally skipping `NULL`.
    ///
    /// # Errors
    /// Report invalid projection width or a missing prepared shape.
    fn gather_keys_ordered(
        &mut self,
        shape: &Shape,
        column: ColumnNumber,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<S::Table, OperatorFault>;
}
