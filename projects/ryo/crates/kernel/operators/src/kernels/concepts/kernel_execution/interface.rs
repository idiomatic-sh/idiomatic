//! A single execution retains exclusive access to the worker up to publication or rollback.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::kernels::types::Evaluation;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// A single execution retains exclusive access to the worker up to publication or rollback.
pub trait KernelExecutionServicePort<'scope, 'frame> {
    /// Active store for this execution.
    type Store: Tables + 'frame;
    /// Driver for recursively requested nodes.
    type Driver: RunDriverServicePort<Self::Store> + 'frame;
    /// Input relations selected by the driver.
    type Inputs: PlanInputsServicePort<Self::Store> + 'frame;
    /// File symbols and rendering state.
    type File: FileResourcesServicePort + 'frame;
    /// Selected implementations available to the physical operators.
    type Worker: ObservationServicePort
        + WorkerPoliciesServicePort
        + OrderedSetsBindingServicePort
        + PairedBindingServicePort
        + 'scope;
    /// Hold the selected worker independently of a mutable frame reborrow.
    fn worker(&self) -> &'scope Self::Worker;
    /// Use this invocation's state until the next transition.
    fn frame(
        &mut self,
    ) -> &mut Evaluation<'frame, Self::Driver, Self::Store, Self::Inputs, Self::File>;
    /// Session selected by the execution worker for the active frame borrow.
    type OrderedSets<'active>: OrderedSetsServicePort<'active, 'frame, Self::Store>
    where
        Self: 'active,
        'scope: 'active,
        'frame: 'active;
    /// Bind the worker-selected set operations to this frame without replacing its state.
    fn ordered_sets<'active>(&'active mut self) -> Self::OrderedSets<'active>
    where
        'scope: 'active,
        'frame: 'active;
    /// Resolve the prepared step and balance any outstanding probes on failure.
    ///
    /// # Errors
    /// Returns the operator fault if resolving or running the prepared step fails.
    fn execute(self, step: &PreparedStep) -> Result<(), OperatorFault>;
}
