//! Bind read-only probes to one active worker frame.
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::types::FileBuffers;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::stops::concepts::sets::interface::SetsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Borrow the current frame only while inspecting a predicate.
pub trait SetsBindingServicePort: Send + Sync {
    /// Configuration retained between probes.
    type Policy;
    /// Borrow the selected probe configuration before inspecting the frame.
    fn probe_policy(&self) -> &Self::Policy;
    /// Probe the current tree and filled relations.
    type Probe<'a, S, P, F>: SetsServicePort
        + From<(&'a Self::Policy, &'a F, &'a FileBuffers<S>, &'a P)>
        + 'a
    where
        Self: 'a,
        F: ScalarSelectionServicePort + 'a,
        S: WorkerTablesServicePort + 'a,
        P: PlanInputsServicePort<S> + 'a;
}
