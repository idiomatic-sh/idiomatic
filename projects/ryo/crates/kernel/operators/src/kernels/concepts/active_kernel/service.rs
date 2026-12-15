//! Activate the configured worker for a single prepared step.
use super::interface::ActiveKernelServicePort;
use crate::kernels::concepts::execution_binding::interface::ExecutionBindingServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort as _;
use crate::kernels::types::{Evaluation, KernelOutcome, KernelRun, PreparedStep};
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use crate::run::interface::{PlanInputs, Resources};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Exclusive resources for a single operation.
pub(super) struct ActiveKernelService<'a, K, D, P, R> {
    /// Kernel choice used for this request.
    kernels: &'a K,
    /// Recursive upstream execution.
    driver: &'a D,
    /// File-local providers.
    inputs: &'a mut P,
    /// Dictionary and rendering resources.
    resources: &'a mut R,
}

impl<'a, K, D, P, R> ActiveKernelService<'a, K, D, P, R> {
    /// Retain the selected providers only through the requested step.
    pub(super) const fn new(
        kernels: &'a K,
        driver: &'a D,
        inputs: &'a mut P,
        resources: &'a mut R,
    ) -> Self {
        Self {
            kernels,
            driver,
            inputs,
            resources,
        }
    }
}

impl<'a, S, K, D, P, R> ActiveKernelServicePort<'a, S> for ActiveKernelService<'a, K, D, P, R>
where
    S: Tables + 'a,
    K: ExecutionBindingServicePort,
    D: RunDriverServicePort<S>,
    P: PlanInputs<S>,
    R: Resources,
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
        let answer = self.kernels.execution(&mut frame).execute(step);
        KernelOutcome {
            answer,
            rows_in: frame.rows_in,
            output: frame.output,
        }
    }
}
