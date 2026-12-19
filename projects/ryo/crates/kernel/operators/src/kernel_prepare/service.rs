//! Route each operation to its selected binder and executor.
use crate::active_kernel::interface::ActiveKernelSessionServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::{KernelPrepareServicePort, OperatorShapeServicePort};
use crate::kernel_prepare::types::{CompileScopeId, PreparedStep};
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::{DispatchFrame, KernelOutcome, KernelRun};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall as Call, OperatorName};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::PreparedNode;
use crate::prepare::types::PreparedProgram;
use crate::run::schema::ProgramNode;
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

/// Immutable choices shared by preparation and every active dispatch.
#[derive(Clone, Debug)]
pub(super) struct Routes<K, X, I> {
    /// Handles all operators except the selected name.
    primary: K,
    /// Identity shared by preparation and execution.
    name: OperatorName,
    /// Handles the selected operation.
    replacement: X,
    /// Record the selected branch on the composing worker.
    kit: I,
}

/// The worker owns its routes. Each activation borrows them until publication.
#[derive(Clone, Debug)]
pub(super) struct KernelPrepareService<Owner, Frame = ()> {
    /// The selected routes, owned at construction and borrowed for dispatch.
    routes: Owner,
    /// Only an active dispatch owns an exclusive file loan.
    frame: Frame,
}

impl<K, X, I: Instruments> KernelPrepareService<Routes<K, X, I>> {
    /// Retain the same caller-selected kernel sets for both preparation and execution.
    pub(super) const fn new(primary: K, name: OperatorName, replacement: X, kit: I) -> Self {
        Self {
            routes: Routes {
                primary,
                name,
                replacement,
                kit,
            },
            frame: (),
        }
    }
}

impl<K, X, I> AsRef<Routes<K, X, I>> for KernelPrepareService<Routes<K, X, I>> {
    fn as_ref(&self) -> &Routes<K, X, I> {
        &self.routes
    }
}

impl<I: Instruments, K: KernelPrepareServicePort, X: KernelPrepareServicePort>
    OperatorShapeServicePort<Call> for KernelPrepareService<Routes<K, X, I>>
{
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.routes.kit.measure_result(
            concat!(module_path!(), stringify!(::shape_of)).into(),
            || {
                if OperatorName::from(call) == self.routes.name {
                    self.routes.replacement.shape_of(call, inputs)
                } else {
                    self.routes.primary.shape_of(call, inputs)
                }
            },
        )
    }
}
impl<I: Instruments, K: KernelPrepareServicePort, X: KernelPrepareServicePort>
    KernelPrepareServicePort for KernelPrepareService<Routes<K, X, I>>
{
    fn begin_compile_scope(&self) -> CompileScopeId {
        KernelPrepareServicePort::begin_compile_scope(&self.routes.primary)
    }

    fn end_compile_scope(&self, scope: CompileScopeId) {
        KernelPrepareServicePort::end_compile_scope(&self.routes.primary, scope);
        KernelPrepareServicePort::end_compile_scope(&self.routes.replacement, scope);
    }

    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.routes.kit.measure_result(
            concat!(module_path!(), stringify!(::prepare)).into(),
            || {
                if OperatorName::from(PreparedNode::from((program, node)).call) == self.routes.name
                {
                    self.routes
                        .replacement
                        .prepare(program, node, inputs, kind_words, symbols)
                } else {
                    self.routes
                        .primary
                        .prepare(program, node, inputs, kind_words, symbols)
                }
            },
        )
    }
}

impl<K: ScalarBindingsServicePort, X, I> ScalarBindingsServicePort
    for KernelPrepareService<Routes<K, X, I>>
{
    type Selection = K::Selection;
    fn selected_functions(&self) -> &Self::Selection {
        self.routes.primary.selected_functions()
    }
}

impl<
    I: Instruments,
    Store: Tables,
    K: KernelsServicePort<Store>,
    X: KernelsServicePort<Store, Selection = K::Selection>,
> KernelsServicePort<Store> for KernelPrepareService<Routes<K, X, I>>
{
    fn prepare_for_run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.routes.kit.measure_result(
            concat!(module_path!(), stringify!(::prepare_for_run)).into(),
            || {
                let bound = ProgramNode::try_from((program, NodeAddress::from(node)))
                    .map(|bound| bound.0)
                    .map_err(|_missing| OperatorFault::NotRun)?;
                if OperatorName::from(&bound.call) == self.routes.name {
                    self.routes
                        .replacement
                        .prepare_for_run(program, node, kind_words, symbols)
                } else {
                    self.routes
                        .primary
                        .prepare_for_run(program, node, kind_words, symbols)
                }
            },
        )
    }

    type Active<'a, D, P, R>
        = KernelPrepareService<&'a Routes<K, X, I>, DispatchFrame<'a, D, Store, P, R>>
    where
        Self: 'a,
        Store: 'a,
        D: RunDriverServicePort<Store> + 'a,
        P: PlanInputsServicePort<Store> + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<'a, K, X, I, Owner: AsRef<Routes<K, X, I>>, D, P, R, Store: Tables + 'a>
    From<(
        &'a Owner,
        &'a D,
        &'a mut P,
        &'a mut R,
        FrameLoan<&'a mut FileBuffers<Store>>,
        Option<Store::Reader<'a>>,
        KernelRun<'a, Store>,
    )> for KernelPrepareService<&'a Routes<K, X, I>, DispatchFrame<'a, D, Store, P, R>>
{
    fn from(
        (worker, driver, inputs, resources, buffers, primary_reader, run): (
            &'a Owner,
            &'a D,
            &'a mut P,
            &'a mut R,
            FrameLoan<&'a mut FileBuffers<Store>>,
            Option<Store::Reader<'a>>,
            KernelRun<'a, Store>,
        ),
    ) -> Self {
        Self {
            routes: worker.as_ref(),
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

impl<'a, S, K, X, I, D, P, R> ActiveKernelSessionServicePort<'a, S>
    for KernelPrepareService<&'a Routes<K, X, I>, DispatchFrame<'a, D, S, P, R>>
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
        let routes = self.routes;
        let kit = &routes.kit;
        kit.measure(point, || {
            let DispatchFrame {
                driver,
                inputs,
                resources,
                buffers,
                primary_reader,
                run,
            } = self.frame;
            let result = if step.0.name == routes.name {
                X::Active::from((
                    &routes.replacement,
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
                    &routes.primary,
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
