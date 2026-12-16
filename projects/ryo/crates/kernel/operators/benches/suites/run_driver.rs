//! Replay the run driver and observe its active kernel dispatch in worker workflows.
use crate::builder::{self, Work};
use crate::fixtures::{self, Oracle, Services};
use crate::tables::{Store, TestTable};
use instrumentation::Instruments;
use ryo_operators::active_kernel::interface::ActiveKernelServicePort;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::kernel_prepare::interface::OperatorShapeServicePort;
use ryo_operators::kernels::interface::KernelsServicePort;
use ryo_operators::kernels::types::{KernelOutcome, KernelRun, PreparedStep};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NodeTable;
use ryo_operators::run_driver::interface::RunDriverServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Restore the captured input, worker and independent row oracle for this service.
pub(crate) struct RunDriverReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for RunDriverReplay
{
    const OPERATION: OperationId = OperationId::new("run.driver");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, words, (tree, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let recorder = kit.at_point("operators.run");
        let services = bind(recorder.clone(), &tree, words.clone());
        fixtures::prepare(
            (tree, services),
            words,
            capture,
            recorder,
            true,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Observe an entire kernel loan, including work delegated to the selected policies.
#[derive(Clone, Debug)]
pub(crate) struct DirectKernel<K, I>(pub(crate) K, pub(crate) I);
impl<I: Instruments, K: KernelPrepareServicePort> OperatorShapeServicePort<OperatorCall>
    for DirectKernel<K, I>
{
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.0.shape_of(call, inputs)
    }
}
impl<I: Instruments, K: KernelPrepareServicePort> KernelPrepareServicePort for DirectKernel<K, I> {
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.0.prepare(program, node, inputs, kind_words, symbols)
    }
}
impl<I: Instruments, S: WorkerTablesServicePort, K: KernelsServicePort<S>> KernelsServicePort<S>
    for DirectKernel<K, I>
{
    type Selection = K::Selection;
    type Active<'a, D, P, R>
        = DirectKernel<K::Active<'a, D, P, R>, I>
    where
        Self: 'a,
        S: 'a,
        D: RunDriverServicePort<S> + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<'a, K: 'a, I: Instruments, D: 'a, P: 'a, R: 'a, A>
    From<(&'a DirectKernel<K, I>, &'a D, &'a mut P, &'a mut R)> for DirectKernel<A, I>
where
    A: From<(&'a K, &'a D, &'a mut P, &'a mut R)>,
{
    fn from(
        (worker, driver, inputs, resources): (&'a DirectKernel<K, I>, &'a D, &'a mut P, &'a mut R),
    ) -> Self {
        Self(
            A::from((&worker.0, driver, inputs, resources)),
            worker.1.clone(),
        )
    }
}

impl<'a, S: WorkerTablesServicePort + 'a, K: ActiveKernelServicePort<'a, S>, I: Instruments>
    ActiveKernelServicePort<'a, S> for DirectKernel<K, I>
{
    fn kernel(self, step: &PreparedStep, run: KernelRun<'a, S>) -> KernelOutcome<S::Table> {
        let point = "operators.policy.kernel".into();
        self.1.measure(point, || {
            let outcome = self.0.kernel(step, run);
            let status = if outcome.as_ref().is_ok() {
                "Succeeded"
            } else {
                "Failed"
            };
            self.1.outcome(point, status.into());
            outcome
        })
    }
}
