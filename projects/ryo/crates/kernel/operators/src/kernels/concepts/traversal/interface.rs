//! One-shot traversal over readers selected by the pull plan.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::BoundNode;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// A traversal consumes its reader set and publishes at most once.
pub trait TraversalSessionServicePort {
    /// Run the prepared traversal or reject an unrelated node before accessing its inputs.
    ///
    /// # Errors
    /// Reports a missing reader, incompatible node, or publication failure.
    fn traverse(self, node: &BoundNode) -> Result<(), OperatorFault>;
}

/// Select the traversal once, then lend its recorder and the worker's physical policies.
pub trait TraversalServicePort: Clone + Send + Sync {
    /// Retained policy for a physical traversal.
    type Policy;
    /// Borrow the same policy for every traversal.
    fn walk_policy(&self) -> &Self::Policy;
    /// An exclusive traversal over this frame and these already-open readers.
    type Session<'a, 'p, 'r, 'frame, T, D, S, P, R>: TraversalSessionServicePort
        + From<(
            &'a Self::Policy,
            &'a T,
            &'a mut Evaluation<'frame, D, S, P, R>,
            Option<&'a S::Reader<'p>>,
            [Option<S::Reader<'r>>; 3],
        )> + 'a
    where
        Self: 'a,
        'p: 'a,
        'r: 'a,
        'frame: 'a,
        T: PhysicalBindingsServicePort + 'a,
        D: 'frame,
        S: Tables + 'frame + 'p + 'r,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}
