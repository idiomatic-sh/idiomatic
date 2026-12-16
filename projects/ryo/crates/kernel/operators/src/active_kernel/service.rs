//! Activate the configured worker for a single prepared step.
use super::interface::ActiveKernelServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort as _;
use crate::kernels::types::{Evaluation, KernelOutcome, KernelRun, PreparedStep};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Exclusive resources for a single operation.
pub(crate) struct ActiveKernelService<'a, I, K, D, P, R> {
    /// Recorder selected for the active worker.
    kit: &'a I,
    /// Kernel choice used for this request.
    kernels: &'a K,
    /// Recursive upstream execution.
    driver: &'a D,
    /// File-local providers.
    inputs: &'a mut P,
    /// Dictionary and rendering resources.
    resources: &'a mut R,
}

impl<'a, I: Instruments, K, D, P, R> ActiveKernelService<'a, I, K, D, P, R> {
    /// Retain the selected providers only through the requested step.
    pub(super) const fn new(
        kit: &'a I,
        kernels: &'a K,
        driver: &'a D,
        inputs: &'a mut P,
        resources: &'a mut R,
    ) -> Self {
        Self {
            kit,
            kernels,
            driver,
            inputs,
            resources,
        }
    }
}

impl<'a, I: Instruments, K: ObservationServicePort<Kit = I>, D, P, R>
    From<(&'a K, &'a D, &'a mut P, &'a mut R)> for ActiveKernelService<'a, I, K, D, P, R>
{
    fn from((worker, driver, inputs, resources): (&'a K, &'a D, &'a mut P, &'a mut R)) -> Self {
        Self::new(
            worker.operation_observer(),
            worker,
            driver,
            inputs,
            resources,
        )
    }
}

impl<'a, S, I: Instruments, K, D, P, R> ActiveKernelServicePort<'a, S>
    for ActiveKernelService<'a, I, K, D, P, R>
where
    S: Tables + 'a,
    K: ExecutionBindingServicePort,
    D: RunDriverServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    fn kernel(self, step: &PreparedStep, run: KernelRun<'a, S>) -> KernelOutcome<S::Table> {
        let mut frame = Evaluation {
            driver: self.driver,
            inputs: self.inputs,
            resources: self.resources,
            program: run.program,
            node: run.node,
            buffers: run.buffers,
            excluded: run.excluded,
            frame_slots: run.frame_slots,
            primary_reader: run.primary_reader,
            rows_in: run.rows_in,
            output: run.output,
        };
        let answer = self
            .kit
            .measure_result(concat!(module_path!(), stringify!(::kernel)).into(), || {
                self.kernels.execution(&mut frame).execute(step)
            });
        KernelOutcome {
            answer,
            rows_in: frame.rows_in,
            output: frame.output,
        }
    }
}
