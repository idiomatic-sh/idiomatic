//! Route each operation to its selected binder and executor.
use super::interface::{KernelPrepareServicePort, OperatorShapeServicePort};
use super::types::PreparedStep;
use crate::active_kernel::interface::ActiveKernelServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::{DispatchFrame, KernelOutcome, KernelRun};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall as Call, OperatorName};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::PreparedNode;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::types::FileBuffers;
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind one operator to a replacement without changing the other kernels.
#[derive(Clone, Debug)]
pub(super) struct KernelPrepareService<K, X, I, Frame = ()> {
    /// Handles all operators except the selected name.
    primary: K,
    /// Identity shared by preparation and execution.
    name: OperatorName,
    /// Handles the selected operation.
    replacement: X,
    /// Record the selected branch on the composing worker.
    kit: I,
    /// Only an active dispatch owns an exclusive file loan.
    frame: Frame,
}

impl<K, X, I: Instruments> KernelPrepareService<K, X, I> {
    /// Retain the same caller-selected kernel sets for both preparation and execution.
    pub(super) const fn new(primary: K, name: OperatorName, replacement: X, kit: I) -> Self {
        Self {
            primary,
            name,
            replacement,
            kit,
            frame: (),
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
                if OperatorName::from(call) == self.name {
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
                if OperatorName::from(PreparedNode::from((program, node)).call) == self.name {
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

impl<K: ScalarBindingsServicePort, X, I> ScalarBindingsServicePort
    for KernelPrepareService<K, X, I>
{
    type Selection = K::Selection;
    fn selected_functions(&self) -> &Self::Selection {
        self.primary.selected_functions()
    }
}

impl<
    I: Instruments,
    Store: Tables,
    K: KernelsServicePort<Store>,
    X: KernelsServicePort<Store, Selection = K::Selection>,
> KernelsServicePort<Store> for KernelPrepareService<K, X, I>
{
    fn prepare_for_run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::prepare_for_run)).into(),
            || {
                let bound = <&BoundNode>::try_from((program, NodeAddress::from(node)))
                    .map_err(|_missing| OperatorFault::NotRun)?;
                if OperatorName::from(&bound.call) == self.name {
                    self.replacement
                        .prepare_for_run(program, node, kind_words, symbols)
                } else {
                    self.primary
                        .prepare_for_run(program, node, kind_words, symbols)
                }
            },
        )
    }

    type Active<'a, D, P, R>
        = KernelPrepareService<&'a K, &'a X, &'a I, DispatchFrame<'a, D, Store, P, R>>
    where
        Self: 'a,
        Store: 'a,
        D: RunDriverServicePort<Store> + 'a,
        P: PlanInputsServicePort<Store> + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<'a, K, X, I, D, P, R, Store: Tables + 'a>
    From<(
        &'a KernelPrepareService<K, X, I>,
        &'a D,
        &'a mut P,
        &'a mut R,
        &'a mut FileBuffers<Store>,
        Option<Store::Reader<'a>>,
        KernelRun<'a, Store>,
    )> for KernelPrepareService<&'a K, &'a X, &'a I, DispatchFrame<'a, D, Store, P, R>>
{
    fn from(
        (worker, driver, inputs, resources, buffers, primary_reader, run): (
            &'a KernelPrepareService<K, X, I>,
            &'a D,
            &'a mut P,
            &'a mut R,
            &'a mut FileBuffers<Store>,
            Option<Store::Reader<'a>>,
            KernelRun<'a, Store>,
        ),
    ) -> Self {
        Self {
            primary: &worker.primary,
            replacement: &worker.replacement,
            name: worker.name,
            kit: &worker.kit,
            frame: DispatchFrame {
                driver,
                inputs,
                resources,
                buffers,
                primary_reader,
                run,
            },
        }
    }
}

impl<'a, S, K, X, I, D, P, R> ActiveKernelServicePort<'a, S>
    for KernelPrepareService<&'a K, &'a X, &'a I, DispatchFrame<'a, D, S, P, R>>
where
    S: Tables + 'a,
    K: KernelsServicePort<S>,
    X: KernelsServicePort<S>,
    I: Instruments,
    D: RunDriverServicePort<S>,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
{
    fn kernel(self, step: &PreparedStep) -> KernelOutcome<S::Table> {
        let point = concat!(module_path!(), stringify!(::kernel)).into();
        let kit = self.kit;
        kit.measure(point, || {
            let DispatchFrame {
                driver,
                inputs,
                resources,
                buffers,
                primary_reader,
                run,
            } = self.frame;
            let result = if step.as_ref().name == self.name {
                X::Active::from((
                    self.replacement,
                    driver,
                    inputs,
                    resources,
                    buffers,
                    primary_reader,
                    run,
                ))
                .kernel(step)
            } else {
                K::Active::from((
                    self.primary,
                    driver,
                    inputs,
                    resources,
                    buffers,
                    primary_reader,
                    run,
                ))
                .kernel(step)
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
