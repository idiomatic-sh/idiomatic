//! Enter the worker with one exclusive evaluation frame.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use crate::kernels::concepts::selection_worker::interface::SelectionWorkerServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::kernels::{
    concepts::kernel_execution::interface::KernelExecutionServicePort, types::Evaluation,
};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select the frame constructor once, before the worker sees any input.
pub trait ExecutionBindingServicePort: Clone + Send + Sync {
    /// Observer for the handoff into a new execution.
    type Kit: Instruments;
    /// The recorder configured by the owner of this binding.
    fn observer(&self) -> &Self::Kit;
    /// An invocation borrows its worker and the caller's exclusive frame.
    type Session<'a, 'frame, O, D, S, P, R>: KernelExecutionServicePort<'a, 'frame, Store = S, Worker = O>
        + From<(&'a Self, &'a O, &'a mut Evaluation<'frame, D, S, P, R>)>
        + 'a
    where
        Self: 'a,
        'frame: 'a,
        O: KernelPrepareServicePort
            + WorkerPoliciesServicePort
            + OrderedSetsBindingServicePort
            + SelectionWorkerServicePort
            + 'a,
        D: RunDriverServicePort<S> + 'frame,
        S: Tables + 'frame,
        P: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}
