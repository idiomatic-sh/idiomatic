//! Replay the run driver and observe its active kernel dispatch in worker workflows.
use super::operator_catalog::ObservedCapture;
use crate::builder::{self, Work};
use crate::fixtures::{self, Oracle, PartitionGraph, Services};
use crate::tables::TestWriter;
use crate::tables::{Store, TestTable};
use instrumentation::Instruments;
use ryo_operators::active_kernel::interface::ActiveKernelServicePort;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::kernel_prepare::interface::OperatorShapeServicePort;
use ryo_operators::kernel_prepare::types::PreparedStep;
use ryo_operators::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use ryo_operators::kernels::concepts::traversal_binding::types::QueueLoan;
use ryo_operators::kernels::concepts::worklist_kernel::interface::{
    WorklistKernelServicePort, WorklistKernelSessionServicePort as _,
};
use ryo_operators::kernels::interface::KernelsServicePort;
use ryo_operators::kernels::types::{KernelOutcome, KernelRun};
use ryo_operators::operator_catalog::collections::operators::worklist::types::WorkQueue;
use ryo_operators::operator_catalog::concepts::capture_dictionary::interface::CaptureDictionaryService;
use ryo_operators::operator_catalog::concepts::capture_walk::interface::CaptureWalkService;
use ryo_operators::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkService;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::WorklistArguments;
use ryo_operators::operator_catalog::types::{OperatorCall, OperatorName};
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{FileBuffers, NodeTable};
use ryo_operators::run_driver::interface::RunDriverServicePort;
use ryo_operators::scalar_bindings::interface::ScalarBindingsServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::marker::PhantomData;
use std::num::NonZeroU64;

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
impl<K: ScalarBindingsServicePort, I> ScalarBindingsServicePort for DirectKernel<K, I> {
    type Selection = K::Selection;
    fn selected_functions(&self) -> &Self::Selection {
        self.0.selected_functions()
    }
}
impl<I: Instruments, S: WorkerTablesServicePort, K: KernelsServicePort<S>> KernelsServicePort<S>
    for DirectKernel<K, I>
{
    fn prepare_for_run(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.0.prepare_for_run(program, node, kind_words, symbols)
    }

    type Active<'a, D, P, R>
        = DirectKernel<K::Active<'a, D, P, R>, I>
    where
        Self: 'a,
        S: 'a,
        D: RunDriverServicePort<S> + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}

impl<'a, K: 'a, I: Instruments, D: 'a, P: 'a, R: 'a, A, S: WorkerTablesServicePort + 'a>
    From<(
        &'a DirectKernel<K, I>,
        &'a D,
        &'a mut P,
        &'a mut R,
        &'a mut FileBuffers<S>,
        Option<S::Reader<'a>>,
        KernelRun<'a, S>,
    )> for DirectKernel<A, I>
where
    A: From<(
        &'a K,
        &'a D,
        &'a mut P,
        &'a mut R,
        &'a mut FileBuffers<S>,
        Option<S::Reader<'a>>,
        KernelRun<'a, S>,
    )>,
{
    fn from(
        (worker, driver, inputs, resources, buffers, primary_reader, run): (
            &'a DirectKernel<K, I>,
            &'a D,
            &'a mut P,
            &'a mut R,
            &'a mut FileBuffers<S>,
            Option<S::Reader<'a>>,
            KernelRun<'a, S>,
        ),
    ) -> Self {
        Self(
            A::from((
                &worker.0,
                driver,
                inputs,
                resources,
                buffers,
                primary_reader,
                run,
            )),
            worker.1.clone(),
        )
    }
}

impl<'a, S: WorkerTablesServicePort + 'a, K: ActiveKernelServicePort<'a, S>, I: Instruments>
    ActiveKernelServicePort<'a, S> for DirectKernel<K, I>
{
    fn kernel(self, step: &PreparedStep) -> KernelOutcome<S::Table> {
        let point = "operators.policy.kernel".into();
        self.1.measure(point, || {
            let outcome = self.0.kernel(step);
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

/// Typed selection of one kernel call preserved by the historical worker capture.
pub(crate) trait WorkerCase {
    /// Operation selected by the replay CLI.
    const OPERATION: OperationId;
    /// Real registered operator whose arguments must match the historical invocation.
    const KIND: OperatorName;
    /// The measured entry and its call cardinality.
    const CALLS: NonZeroU64 = NonZeroU64::MIN;
    /// Whether to visit the captured closure in driver order via its single consumer.
    const SEED_CLOSURE: bool = false;
    /// Recorder matching the selected operation.
    type Observer: Instruments;
    /// Choose the recorder before constructing the worker.
    fn observer(kit: RecordingKit) -> Self::Observer;
}

/// Select an exact production point and the graph that exercises it.
pub(crate) trait PartitionCase {
    /// Number of independent measured calls in this file execution.
    const CALLS: NonZeroU64 = NonZeroU64::MIN;
    /// Select this independent operation from the capture.
    const OPERATION: OperationId;
    /// Select a production component or the ordinary policy workflow.
    type Observer: Instruments;
    /// Select the recorder at the replay boundary.
    fn observer(kit: RecordingKit) -> Self::Observer;
    /// Reconstruct the plan matching the expected rows.
    const GRAPH: PartitionGraph;
}

/// Eligibility and descent each consult the partition boundary.
pub(crate) struct Lookup;
impl PartitionCase for Lookup {
    const OPERATION: OperationId = OperationId::new("kernel.partition-lookup");
    const CALLS: NonZeroU64 = NonZeroU64::new(2).expect("partition checks");
    type Observer = ComponentKit;
    fn observer(kit: RecordingKit) -> ComponentKit {
        kit.at_batch_point("ryo_operators::kernels::concepts::partition_binding::service::lookup")
    }
    const GRAPH: PartitionGraph = PartitionGraph::Ordered;
}
/// Check both lookups and the final vacancy before the restricted descent.
pub(crate) struct Vacancy;
impl PartitionCase for Vacancy {
    const OPERATION: OperationId = OperationId::new("kernel.partition-slots");
    const CALLS: NonZeroU64 = NonZeroU64::new(3).expect("partition checks");
    type Observer = ComponentKit;
    fn observer(kit: RecordingKit) -> ComponentKit {
        kit.at_batch_point("ryo_operators::kernels::concepts::partition_binding::service::slots")
    }
    const GRAPH: PartitionGraph = PartitionGraph::Ordered;
}
/// Rebuild the selected graph outside the measured call.
pub(crate) struct PartitionReplay<P>(PhantomData<P>);
impl<
    Bind: FnOnce(P::Observer, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    P: PartitionCase,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for PartitionReplay<P>
{
    const OPERATION: OperationId = P::OPERATION;
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        if capture.operation_count(P::OPERATION)? != P::CALLS.get() {
            return Err(fixtures::err(
                "unexpected call count for the partition execution",
            ));
        }
        let input =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let observer = P::observer(kit);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        let prepared =
            fixtures::partition_work(file_tree, dictionaries.clone(), input, P::GRAPH, observer)?;
        Ok(Preparation { prepared, expected })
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

/// Verify the ordered policy chosen on the archived as-of rows.
pub(crate) struct AsOfPolicy;
impl WorkerCase for AsOfPolicy {
    const KIND: OperatorName = OperatorName::AsOf;
    const OPERATION: OperationId = OperationId::new("policy.as-of");
    type Observer = RecordingKit;
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
}
/// Verify the ordered policy chosen on the archived matching pairs.
pub(crate) struct OrderedMatchPolicy;
impl WorkerCase for OrderedMatchPolicy {
    const KIND: OperatorName = OperatorName::OrderedMatch;
    const OPERATION: OperationId = OperationId::new("policy.ordered-match");
    type Observer = RecordingKit;
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
}
/// Check membership projection against the archived set difference.
pub(crate) struct DifferencePolicy;
impl WorkerCase for DifferencePolicy {
    const KIND: OperatorName = OperatorName::Difference;
    const OPERATION: OperationId = OperationId::new("policy.difference");
    type Observer = RecordingKit;
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
}

/// Check the selected kernel independently of the plan and item dispatch before timing.
/// The historical replay still checks the full worker, schema and dictionary.
pub(super) fn check_worklist<B, P>(
    worker: &B,
    pair: &P,
    arguments: &WorklistArguments,
    shapes: &[Shape],
    tables: &[TestTable],
    output: &Shape,
    expected: &[Vec<u64>],
) -> Result<(), ReplayError>
where
    B: WorklistKernelServicePort,
    P: PairedBindingServicePort,
{
    let ([roots, edges, lattice], [root_shape, edge_shape, lattice_shape]) = (tables, shapes)
    else {
        return Err(fixtures::err(
            "expected roots, edges and lattice in declaration order",
        ));
    };
    let mut queue = WorkQueue::default();
    let mut writer = TestWriter::new(output);
    {
        let left = roots.reader();
        let right = edges.reader();
        let bounds = lattice.reader();
        let columns = P::Pair::from((pair.pair_policy(), &left, &right, [], &mut writer));
        let loan = QueueLoan::from((columns, &bounds, &mut queue));
        let mut kernel = B::Session::from((worker.propagation_policy(), loan));
        kernel
            .write_worklist(arguments, root_shape, edge_shape, lattice_shape)
            .map_err(fixtures::err)?;
    }
    if writer.finish().rows_as_words() != expected {
        return Err(fixtures::err(
            "direct worklist rows differ from the captured answer",
        ));
    }
    Ok(())
}

/// Preserve the original dispatch, cache and publication around the timed policy.
pub(crate) fn capture_worker<Tree, Words>(
    kit: ComponentKit,
    tree: &Tree,
    words: Words,
) -> Services<
    impl KernelPrepareServicePort + use<Tree, Words>,
    impl RunServicePort<Store> + use<Tree, Words>,
    impl LogicalProgramServicePort + use<Tree, Words>,
>
where
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    let unary = builder::unary_with(
        kit.clone(),
        words.clone(),
        ObservedCapture(
            CaptureDictionaryService(CaptureWalkService::default()),
            kit.clone(),
        ),
        ObservedCapture(OccurrenceSinkService::default(), kit.clone()),
    );
    fixtures::configured(
        kit.clone(),
        builder::prefix(kit.clone(), tree),
        builder::kernels_with_unary(words, kit, unary),
    )
}
