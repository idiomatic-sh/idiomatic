//! Borrow the selected evaluation, grouping and observation policies.
use crate::compare::concepts::evaluation_binding::interface::EvaluationBindingServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::selection_binding::interface::SelectionBindingServicePort;
use crate::observation::interface::ObservationServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
/// Bind the file-owned evaluator, reader set and projection state.
pub trait SelectionWorkerServicePort:
    ObservationServicePort
    + GroupWorkerServicePort
    + EvaluationBindingServicePort
    + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>
{
    /// Retained selection policy chosen at the edge.
    type Binding: SelectionBindingServicePort;
    /// Selection policy for all projections on this worker.
    fn selection(&self) -> &Self::Binding;
}
