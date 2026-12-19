//! Measure the selected operation for the lifetime of one exclusive file loan.
use super::interface::{ActiveKernelServicePort, ActiveKernelSessionServicePort};
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::types::KernelOutcome;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Keep the worker's observer and the chosen invocation together until publication.
#[derive(Clone)]
pub(super) struct ActiveKernelService<I, L = ()> {
    /// Recorder selected for this worker.
    kit: I,
    /// Exclusive access to the dispatch frame during one invocation.
    loan: L,
}
impl<I: Instruments> ActiveKernelService<I> {
    /// Keep the worker configuration independent of invocation data.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit, loan: () }
    }
}
impl<I: Instruments> ActiveKernelServicePort for ActiveKernelService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Session<'a, S, F>
        = ActiveKernelService<&'a I, F>
    where
        Self: 'a,
        S: Tables + 'a,
        F: FnOnce(&PreparedStep) -> KernelOutcome<S::Table> + 'a;
}
impl<'a, I: Instruments, W: ActiveKernelServicePort<Kit = I>, F> From<(&'a W, F)>
    for ActiveKernelService<&'a I, F>
{
    fn from((worker, loan): (&'a W, F)) -> Self {
        Self {
            kit: worker.observer(),
            loan,
        }
    }
}

impl<'a, S: Tables + 'a, I: Instruments, L: FnOnce(&PreparedStep) -> KernelOutcome<S::Table>>
    ActiveKernelSessionServicePort<'a, S> for ActiveKernelService<&'a I, L>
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
