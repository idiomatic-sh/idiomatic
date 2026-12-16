//! Select a worker that borrows the file for one stop decision.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use crate::stop_file::interface::StopFileServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Apply the selected scalar and predicate rules to an active file.
pub trait DecisionServicePort: Send + Sync {
    /// Worker configuration shared across successive file loans.
    type Policy;
    /// Lend the selected configuration without borrowing file resources.
    fn decision_policy(&self) -> &Self::Policy;
    /// Vocabulary used by the selected evaluator.
    type Selection;
    /// One exclusive frame borrow throughout the recursive check.
    type File<'a, Prefix, S, P, R>: StopFileServicePort<Selection = Self::Selection>
        + From<(
            &'a Self::Policy,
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
