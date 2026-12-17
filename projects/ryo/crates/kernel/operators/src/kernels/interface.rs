//! A kernel worker binds recipes and constructs the corresponding execution.
use super::types::KernelRun;
use crate::active_kernel::interface::ActiveKernelSessionServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::PreparedProgram;
use crate::run::types::FileBuffers;
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::steps::types::PlanNodeId;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// A complete worker must support both preparation and execution for the same store.
///
/// A second activation cannot reuse either mutable file port while the first is live.
///
/// ```compile_fail,E0499
/// # use ryo_operators::{
/// #     file_resources::interface::FileResourcesServicePort,
/// #     kernels::{interface::KernelsServicePort, types::KernelRun},
/// #     plan_inputs::interface::PlanInputsServicePort,
/// #     frame_owner::types::FrameLoan,
/// #     run::types::FileBuffers,
/// #     run_driver::interface::RunDriverServicePort,
/// # };
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # fn activate<'a, S, K, D, P, R>(
/// #     worker: &'a K, driver: &'a D, inputs: &'a mut P, resources: &'a mut R,
/// #     left: FrameLoan<&'a mut FileBuffers<S>>, right: FrameLoan<&'a mut FileBuffers<S>>,
/// #     a: KernelRun<'a, S>, b: KernelRun<'a, S>,
/// # ) where S: WorkerTablesServicePort, K: KernelsServicePort<S>, D: RunDriverServicePort<S>,
/// #     P: PlanInputsServicePort<S>, R: FileResourcesServicePort {
/// let first = K::Active::from((worker, driver, &mut *inputs, &mut *resources, left, None, a));
/// let second = K::Active::from((worker, driver, &mut *inputs, &mut *resources, right, None, b));
/// drop((first, second));
/// # }
/// ```
pub trait KernelsServicePort<S: WorkerTablesServicePort>:
    KernelPrepareServicePort + ScalarBindingsServicePort
{
    /// Bind a missing worker recipe from the program's resolved source schemas.
    ///
    /// # Errors
    /// Return a missing-node fault or the binding fault for this file's symbols.
    fn prepare_for_run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault>;

    /// Bind the worker's execution policy to one exclusive set of file resources.
    ///
    /// A custom kernel can forward the activation loan, but cannot swap out the worker's frame.
    ///
    /// ```compile_fail,E0616
    /// # use ryo_operators::{frame_owner::types::FrameLoan, run::types::FileBuffers};
    /// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
    /// # fn replace<S: WorkerTablesServicePort>(loan: FrameLoan<&mut FileBuffers<S>>, other: &mut FileBuffers<S>) {
    /// std::mem::swap(loan.0, other);
    /// # }
    /// ```
    type Active<'a, D, P, R>: ActiveKernelSessionServicePort<'a, S>
        + From<(
            &'a Self,
            &'a D,
            &'a mut P,
            &'a mut R,
            FrameLoan<&'a mut FileBuffers<S>>,
            Option<S::Reader<'a>>,
            KernelRun<'a, S>,
        )> + 'a
    where
        Self: 'a,
        S: 'a,
        D: RunDriverServicePort<S> + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
