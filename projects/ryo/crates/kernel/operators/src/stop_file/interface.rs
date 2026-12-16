//! Select a worker that borrows the file for one stop decision.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use crate::stops::concepts::decision::interface::DecisionServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Apply the selected scalar and predicate rules to an active file.
pub trait StopFileServicePort: Send + Sync {
    /// Vocabulary used by the selected evaluator.
    type Selection;
    /// One exclusive frame borrow throughout the recursive check.
    type File<'a, Prefix, S, P, R>: DecisionServicePort
        + From<(
            &'a Self,
            &'a Prefix,
            &'a mut FileBuffers<S>,
            &'a P,
            &'a mut R,
        )> + 'a
    where
        Self: 'a,
        Prefix: PrefixServicePort + 'a,
        S: WorkerTablesServicePort + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
