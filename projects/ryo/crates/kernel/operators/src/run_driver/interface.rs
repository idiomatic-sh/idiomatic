//! Execute a producer in the calling node's frame.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileRunServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// Recursively evaluate producers with the execution’s existing frame.
pub trait RunDriverServicePort<S: WorkerTablesServicePort>: Sync {
    /// Borrow the configured syntax worker shared by active scans and lazy probes.
    type Prefix: PrefixServicePort;
    /// Borrow the configured syntax worker.
    fn prefix(&self) -> &Self::Prefix;
    /// Scoped demand with the same borrowed worker frame used by the enclosing evaluation.
    type Demand<'a, P, R>: FileRunServicePort<Table = S::Table>
        + From<(&'a Self, FrameLoan<'a, S>, &'a mut P, &'a mut R)>
        + 'a
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
