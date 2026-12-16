//! Measure the selected operation for the lifetime of one exclusive file loan.
use super::interface::ActiveKernelServicePort;
use crate::kernels::types::{KernelOutcome, PreparedStep};
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Keep the worker's observer and the chosen invocation together until publication.
pub(super) struct ActiveKernelService<'a, I, L> {
    /// Recorder selected for this worker.
    kit: &'a I,
    /// Exclusive access to the dispatch frame.
    loan: L,
}
impl<'a, I: Instruments, L> ActiveKernelService<'a, I, L> {
    /// The caller selects both the observer and the operation.
    pub(super) const fn new(kit: &'a I, loan: L) -> Self {
        Self { kit, loan }
    }
}

impl<'a, S: Tables + 'a, I: Instruments, L: FnOnce(&PreparedStep) -> KernelOutcome<S::Table>>
    ActiveKernelServicePort<'a, S> for ActiveKernelService<'a, I, L>
{
    fn kernel(self, step: &PreparedStep) -> KernelOutcome<S::Table> {
        let point = concat!(module_path!(), stringify!(::kernel)).into();
        self.kit.measure(point, || {
            let result = (self.loan)(step);
            let status = if result.as_ref().is_ok() {
                stringify!(Succeeded)
            } else {
                stringify!(Failed)
            };
            self.kit.outcome(point, status.into());
            result
        })
    }
}
