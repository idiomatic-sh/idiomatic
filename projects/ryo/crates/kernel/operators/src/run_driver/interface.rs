//! Execute a producer in the calling node's frame.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Recursively evaluate producers with the execution’s existing frame.
pub trait RunDriverServicePort<S: WorkerTablesServicePort>: Sync {
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Make the requested node with the worker’s current inputs, or return its fault.
    ///
    /// # Errors
    /// Returns the evaluation fault when a provider or the requested kernel cannot supply its rows.
    fn run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputsServicePort<S>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Result<(), OperatorFault>;
    /// Evaluate the as-of selection while excluding the caller’s named keys.
    /// The filtered table remains visible to downstream nodes in the current frame.
    /// Use a restricted frame when the same worker also needs the unfiltered answer.
    ///
    /// # Errors
    /// Returns the evaluation fault when the scoped as-of input or kernel fails.
    fn as_of_excluding(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        excluded_files: &[CellWord],
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputsServicePort<S>,
        resources: &mut impl FileResourcesServicePort,
    ) -> Result<(), OperatorFault>;
    /// Check whether a producer can stop without demanding its inputs.
    fn stopped(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        buffers: &mut FileBuffers<S>,
        inputs: &mut impl PlanInputsServicePort<S>,
        resources: &mut impl FileResourcesServicePort,
    ) -> StopAnswer;
}
