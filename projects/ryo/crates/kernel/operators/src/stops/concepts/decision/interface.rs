//! Select a worker that borrows the file for one stop decision.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixServicePort;
use crate::run::types::FileBuffers;
use crate::stop_file::interface::StopFileServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Apply the selected scalar and predicate rules to an active file.
///
/// A replacement cannot advertise another vocabulary while reusing the original file loan.
///
/// ```compile_fail,E0271
/// # use ryo_operators::{
/// #     file_resources::interface::FileResourcesServicePort,
/// #     plan_inputs::interface::PlanInputsServicePort,
/// #     prefix::interface::PrefixServicePort,
/// #     stops::concepts::decision::interface::DecisionServicePort,
/// # };
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// struct Replacement<D>(D);
/// struct OtherVocabulary;
/// impl<D: DecisionServicePort> DecisionServicePort for Replacement<D> {
///     type Policy = D::Policy;
///     fn decision_policy(&self) -> &Self::Policy { self.0.decision_policy() }
///     type Selection = OtherVocabulary;
///     type File<'a, Prefix, S, P, R> = D::File<'a, Prefix, S, P, R>
///     where
///         Self: 'a,
///         Prefix: PrefixServicePort + 'a,
///         S: WorkerTablesServicePort + 'a,
///         P: PlanInputsServicePort<S> + 'a,
///         R: FileResourcesServicePort + 'a;
/// }
/// ```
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
            FrameLoan<&'a mut FileBuffers<S>>,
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
