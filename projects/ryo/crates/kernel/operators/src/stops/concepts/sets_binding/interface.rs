//! Bind read-only probes to one active worker frame.
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::types::FileBuffers;
use crate::stops::concepts::sets::interface::SetsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Borrow the current frame only while inspecting a predicate.
pub trait SetsBindingServicePort: Send + Sync {
    /// Probe the current tree and filled relations.
    type Probe<'a, S, P>: SetsServicePort + From<(&'a Self, &'a FileBuffers<S>, &'a P)> + 'a
    where
        Self: 'a,
        S: WorkerTablesServicePort + 'a,
        P: PlanInputsServicePort<S> + 'a;
}
