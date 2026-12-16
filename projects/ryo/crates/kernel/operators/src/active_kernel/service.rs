//! Measure the selected operation for the lifetime of one exclusive file loan.
use super::interface::ActiveKernelServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::types::KernelOutcome;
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
        // A fallible span leaves the lending component boundary to the selected item.
        let measured = self.kit.measure_result(point, || {
            let result = (self.loan)(step);
            if result.as_ref().is_ok() {
                Ok(result)
            } else {
                Err(result)
            }
        });
        match measured {
            Ok(result) | Err(result) => result,
        }
    }
}
