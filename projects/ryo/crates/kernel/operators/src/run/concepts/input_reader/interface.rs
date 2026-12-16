//! The `input_reader` contract.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::inputs::types::ResolvedInput;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Acquire rows for the selected execution and retain their handles in caller-provided slots.
pub trait InputReaderServicePort<'p, S: Tables> {
    /// Resolve one producer without triggering an upstream evaluation or a provider fill.
    ///
    /// # Errors
    /// Returns a plan lookup, native projection, or acquisition fault.
    fn resolve_input<'t>(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<ResolvedInput<'p, S::Reader<'t>>, OperatorFault>
    where
        S: 't;
    /// Open a completed producer and account for the input rows.
    ///
    /// # Errors
    /// Returns a plan lookup or acquisition fault if the producer is unavailable.
    fn open_node_input<'t>(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        producer: PlanNodeId,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<S::Reader<'t>, OperatorFault>
    where
        S: 't;
}
