//! Execute a producer in the calling node's frame.
use crate::fact_selection::interface::FactSelectionServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileSessionServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Recursively evaluate producers with the execution’s existing frame.
pub trait RunDriverServicePort<S: WorkerTablesServicePort>: Sync {
    /// Acquisition policy selected for both driver and kernel demands.
    type Facts: FactSelectionServicePort;
    /// Borrow the same policy for every demand.
    fn fact_reader(&self) -> &Self::Facts;
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Scoped demand with the same borrowed worker frame used by the enclosing evaluation.
    type Demand<'a, P, R>: FileSessionServicePort<Table = S::Table>
        + From<(
            &'a Self,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a mut P,
            &'a mut R,
        )> + 'a
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
