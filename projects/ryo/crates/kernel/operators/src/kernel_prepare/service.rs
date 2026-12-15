//! Route each operation to its selected binder and executor.
use super::interface::{KernelPrepareServicePort, OperatorShapeServicePort};
use crate::active_kernel;
use crate::active_kernel::interface::ActiveKernelServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::{KernelOutcome, KernelRun, PreparedStep};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::service as operator_catalog;
use crate::operator_catalog::types::{OperatorCall as Call, OperatorName};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::PreparedNode;
use crate::prepare::types::PreparedProgram;
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind one operator to a replacement without changing the other kernels.
#[derive(Clone, Debug)]
pub(super) struct KernelPrepareService<K, X, I> {
    /// Handles all operators except the selected name.
    primary: K,
    /// Identity shared by preparation and execution.
    name: OperatorName,
    /// Handles the selected operation.
    replacement: X,
    /// Record the selected branch on the composing worker.
    kit: I,
}

impl<K, X, I: Instruments> KernelPrepareService<K, X, I> {
    /// Retain the same caller-selected kernel sets for both preparation and execution.
    pub(super) const fn new(primary: K, name: OperatorName, replacement: X, kit: I) -> Self {
        Self {
            primary,
            name,
            replacement,
            kit,
        }
    }
}

impl<I: Instruments, K: KernelPrepareServicePort, X: KernelPrepareServicePort>
    OperatorShapeServicePort<Call> for KernelPrepareService<K, X, I>
{
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::shape_of)).into(),
            || {
                if operator_catalog::identity(call) == self.name {
                    self.replacement.shape_of(call, inputs)
                } else {
                    self.primary.shape_of(call, inputs)
                }
            },
        )
    }
}
impl<I: Instruments, K: KernelPrepareServicePort, X: KernelPrepareServicePort>
    KernelPrepareServicePort for KernelPrepareService<K, X, I>
{
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::prepare)).into(),
            || {
                if operator_catalog::identity(PreparedNode::from((program, node)).call) == self.name
                {
                    self.replacement
                        .prepare(program, node, inputs, kind_words, symbols)
                } else {
                    self.primary
                        .prepare(program, node, inputs, kind_words, symbols)
                }
            },
        )
    }
}

impl<
    I: Instruments,
    Store: Tables,
    K: KernelsServicePort<Store>,
    X: KernelsServicePort<Store, Selection = K::Selection>,
> KernelsServicePort<Store> for KernelPrepareService<K, X, I>
{
    type Selection = K::Selection;
}

/// Exclusive resources for a single operation.
pub(super) struct RoutedKernelService<'a, K, X, I, D, P, R> {
    /// Kernel choice used for this request.
    kernels: &'a KernelPrepareService<K, X, I>,
    /// Recursive upstream execution.
    driver: &'a D,
    /// File-local providers.
    inputs: &'a mut P,
    /// Dictionary and rendering resources.
    resources: &'a mut R,
}

impl<'a, K, X, I, D, P, R> RoutedKernelService<'a, K, X, I, D, P, R> {
    /// Retain the selected providers only through the requested step.
    pub(super) const fn new(
        kernels: &'a KernelPrepareService<K, X, I>,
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

impl<'a, S, K, X, I, D, P, R> ActiveKernelServicePort<'a, S>
    for RoutedKernelService<'a, K, X, I, D, P, R>
where
    S: Tables + 'a,
    K: KernelsServicePort<S>,
    X: KernelsServicePort<S>,
    I: Instruments,
    D: RunDriverServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    fn kernel(self, step: &PreparedStep, run: KernelRun<'a, S>) -> KernelOutcome<S::Table> {
        let point = concat!(module_path!(), stringify!(::kernel)).into();
        let kit = &self.kernels.kit;
        kit.measure(point, || {
            let result = if step.as_ref().name == self.kernels.name {
                active_kernel::factory::new(
                    &self.kernels.replacement,
                    self.driver,
                    self.inputs,
                    self.resources,
                )
                .kernel(step, run)
            } else {
                active_kernel::factory::new(
                    &self.kernels.primary,
                    self.driver,
                    self.inputs,
                    self.resources,
                )
                .kernel(step, run)
            };
            let outcome = if result.as_ref().is_ok() {
                stringify!(Succeeded)
            } else {
                stringify!(Failed)
            };
            kit.outcome(point, outcome.into());
            result
        })
    }
}
