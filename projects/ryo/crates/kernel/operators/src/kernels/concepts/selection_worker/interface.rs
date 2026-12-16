//! Borrow the selected evaluation, grouping and observation policies.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
/// Bind the file-owned evaluator, reader set and projection state.
pub(crate) trait SelectionWorkerServicePort:
    ObservationServicePort + GroupWorkerServicePort + EvaluationBindingServicePort
{
    /// Retained selection policy chosen at the edge.
    type Binding: SelectionBindingServicePort;
    /// Selection policy for all projections on this worker.
    fn selection(&self) -> &Self::Binding;
}
