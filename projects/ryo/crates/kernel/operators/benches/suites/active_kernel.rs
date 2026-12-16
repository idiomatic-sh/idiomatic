//! Replay active kernel entry and the policy loans used to dispatch captured operations.
use super::run_driver::{DirectKernel, PartitionCase};
use super::stops;
use super::worker::{self, Scan};
use crate::builder::{self, Work};
use crate::fixtures::{self, Oracle, PartitionGraph, Services};
use crate::tables::{Store, TestTable};
use instrumentation::{Instruments, Off};
use op::compare::concepts::binding::interface::BindingServicePort;
use op::compare::concepts::binding::schema::{BindingReply, SelectBindStep, SelectBinder};
use op::compare::concepts::binding_words::interface::BindingWordsServicePort;
use op::file_resources::interface::FileResourcesServicePort;
use op::kernel_prepare::{interface::KernelPrepareServicePort, types::PreparedStep};
use op::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use op::kernels::concepts::ordered_sets::interface::{
    OrderedSetsServicePort, OrderedUnionServicePort,
};
use op::kernels::concepts::ordered_sets::types::RightAccess;
use op::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use op::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use op::kernels::concepts::partition_binding::schema::{
    PartitionEntry, PartitionLookup, SlotAvailability,
};
use op::kernels::concepts::partition_filter::interface::PartitionFilterServicePort;
use op::kernels::concepts::partition_probe::interface::PartitionProbeServicePort;
use op::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use op::kernels::concepts::select_order::interface::SelectOrderServicePort;
use op::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use op::kernels::concepts::select_uniqueness::types::{ProjectionFacts, RowDelivery};
use op::kernels::concepts::selection_access::interface::SelectionAccessServicePort;
use op::kernels::concepts::selection_access::types::{
    AccessPath, CandidateSource, PredicateAdmission,
};
use op::kernels::interface::KernelsServicePort;
use op::kernels::types::{BoundCondition, Evaluation};
use op::operands::types::{NullKeyPolicy, ProbeMark};
use op::operator_catalog::collections::operators::project::types::ProjectWriter;
use op::operator_catalog::collections::operators::union::types::UnionSource;
use op::operator_catalog::concepts::operator_bindings;
use op::operator_catalog::errors::OperatorFault;
use op::operator_catalog::types::{AntijoinArguments, AsOfArguments, OrderedMatchArguments};
use op::plan_inputs::interface::PlanInputsServicePort;
use op::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use op::prepare::types::{BoundNode, PreparedProgram};
use op::run::concepts::inputs::{interface::InputsServicePort, types::ResolvedInput};
use op::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use op::run::concepts::native_keyed::schema::{BucketedScan, NativePartner};
use op::run::concepts::native_probe::interface::NativeProbeServicePort;
use op::run::concepts::{input_reader::interface::InputReaderServicePort, row_groups};
use op::run::interface::RunServicePort;
use op::run::types::{FileBuffers, NodeTable, RunPhase};
use op::scalar_bindings::interface::ScalarBindingsServicePort as _;
use op::scalar_selection::interface::ScalarSelectionServicePort;
use op::steps::types::{PlanNodeId, RelationInput, SourceOrdinal};
use rustc_hash::FxHashSet;
use ryo_operators as op;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::{interface::InternServicePort, types::Dictionary};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{RowCount, RowHit};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;

/// Dispatch timings include nested production work only in workflow replays.
#[derive(Clone)]
struct Trace<T> {
    /// Actual service selected by the composition root.
    inner: T,
    /// Ordinary workflow recorder.
    kit: RecordingKit,
}
/// Restore the same kernel choices while recording which policies each worker requests.
fn kernels(
    words: impl InternServicePort,
    services: impl Instruments,
    kit: RecordingKit,
) -> impl KernelsServicePort<Store, Selection: ScalarSelectionServicePort + Clone + Send + Sync> {
    let bands = Scan(
        op::kernels::concepts::band::factory::new(services.clone()),
        kit.clone(),
    );
    let policies = builder::execution_with_scans(
        services.clone(),
        Scan(
            op::kernels::concepts::unary_binding::factory::new(
                services.clone(),
                words.clone(),
                row_groups::factory::new(services.clone(), ProjectWriter::default()),
                op::kernels::concepts::graph_index_binding::factory::new(
                    services.clone(),
                    op::kernels::concepts::graph_read_binding::factory::new(services.clone()),
                ),
            ),
            kit.clone(),
        ),
        Scan(
            op::run::concepts::writers::factory::new(services.clone()),
            kit.clone(),
        ),
        worker::paired(services.clone(), kit.clone()),
        Scan(
            op::kernels::concepts::axis::factory::new(services.clone()),
            kit.clone(),
        ),
        Scan(
            op::kernels::concepts::selection_scan::factory::new(
                services.clone(),
                bands,
                op::operator_catalog::concepts::candidate_cursor::factory::new(services.clone()),
                op::kernels::concepts::flat_eval::factory::new(services.clone()),
            ),
            kit.clone(),
        ),
    );
    builder::configured_kernels(
        operator_bindings::factory::new(services.clone()),
        Trace {
            inner: op::compare::concepts::binding::factory::new(services.clone(), words),
            kit: kit.clone(),
        },
        services.clone(),
        Trace {
            inner: op::kernels::concepts::selection_access::factory::new(services.clone()),
            kit: kit.clone(),
        },
        Trace {
            inner: op::kernels::concepts::select_uniqueness::factory::new(services),
            kit: kit.clone(),
        },
        Trace {
            inner: policies,
            kit,
        },
    )
}
impl<P: ExecutionPoliciesServicePort> ExecutionPoliciesServicePort for Trace<P> {
    type Evaluator = P::Evaluator;
    fn evaluator(&self) -> &Self::Evaluator {
        self.inner.evaluator()
    }
    type Resolver = Self;
    fn resolver(&self) -> &Self::Resolver {
        self
    }
    type Native = Self;
    fn native(&self) -> &Self::Native {
        self
    }
    type Order = Self;
    fn order(&self) -> &Self::Order {
        self
    }
    type Scans = Self;
    fn scans(&self) -> &Self::Scans {
        self
    }
    type Writers = P::Writers;
    fn writers(&self) -> &Self::Writers {
        self.kit
            .measure("operators.policy.writers".into(), || self.inner.writers())
    }
}
impl<P: ExecutionPoliciesServicePort> ScanBindingsServicePort for Trace<P> {
    type Worklist = <P::Scans as ScanBindingsServicePort>::Worklist;
    fn worklist(&self) -> &Self::Worklist {
        self.inner.scans().worklist()
    }
    type Axis = <P::Scans as ScanBindingsServicePort>::Axis;
    fn hierarchy(&self) -> &Self::Axis {
        self.kit.measure("operators.policy.hierarchy".into(), || {
            self.inner.scans().hierarchy()
        })
    }
    type Unary = <P::Scans as ScanBindingsServicePort>::Unary;
    fn single_source(&self) -> &Self::Unary {
        self.kit
            .measure("operators.policy.single_source".into(), || {
                self.inner.scans().single_source()
            })
    }
    type Paired = <P::Scans as ScanBindingsServicePort>::Paired;
    fn paired_columns(&self) -> &Self::Paired {
        self.kit
            .measure("operators.policy.paired_columns".into(), || {
                self.inner.scans().paired_columns()
            })
    }
    type Sets = Self;
    fn sets(&self) -> &Self::Sets {
        self
    }
    type Partitions = Self;
    fn partitions(&self) -> &Self::Partitions {
        self
    }
    type Selection = <P::Scans as ScanBindingsServicePort>::Selection;
    fn selection(&self) -> &Self::Selection {
        self.kit.measure("operators.policy.selection".into(), || {
            self.inner.scans().selection()
        })
    }
}

/// Policy chosen by the workload before its dispatch points are observed.
type Partitions<P> =
    <<P as ExecutionPoliciesServicePort>::Scans as ScanBindingsServicePort>::Partitions;
impl<P: ExecutionPoliciesServicePort> PartitionBindingServicePort for Trace<P> {
    type Kit = <Partitions<P> as PartitionBindingServicePort>::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.scans().partitions().observer()
    }
    type Probe<'a, S>
        = Trace<<Partitions<P> as PartitionBindingServicePort>::Probe<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a;
    type Filter<'a, S>
        = Trace<<Partitions<P> as PartitionBindingServicePort>::Filter<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a;
}
impl<'a, P: ExecutionPoliciesServicePort, S: Tables> From<(&'a Trace<P>, &'a FileBuffers<S>)>
    for Trace<<Partitions<P> as PartitionBindingServicePort>::Probe<'a, S>>
{
    fn from((policy, frame): (&'a Trace<P>, &'a FileBuffers<S>)) -> Self {
        Self {
            inner: (policy.inner.scans().partitions(), frame).into(),
            kit: policy.kit.clone(),
        }
    }
}
impl<'a, P: ExecutionPoliciesServicePort, S: Tables> From<(&'a Trace<P>, &'a mut FileBuffers<S>)>
    for Trace<<Partitions<P> as PartitionBindingServicePort>::Filter<'a, S>>
{
    fn from((policy, frame): (&'a Trace<P>, &'a mut FileBuffers<S>)) -> Self {
        Self {
            inner: (policy.inner.scans().partitions(), frame).into(),
            kit: policy.kit.clone(),
        }
    }
}
impl<T: PartitionProbeServicePort> PartitionProbeServicePort for Trace<T> {
    fn lookup<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> PartitionLookup<'a> {
        self.kit
            .measure("operators.policy.partition_lookup".into(), || {
                self.inner
                    .lookup(program, phase, target_id, target_col, driver_rows)
            })
    }
    fn slots(&self, nodes: &[PlanNodeId]) -> SlotAvailability {
        self.kit
            .measure("operators.policy.partition_slots".into(), || {
                self.inner.slots(nodes)
            })
    }
}
impl<S: Tables, T: PartitionFilterServicePort<S>> PartitionFilterServicePort<S> for Trace<T> {
    fn restrict_source(
        &mut self,
        entry: &PartitionEntry<'_>,
        source: &S::Reader<'_>,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<NodeTable<S::Table>, OperatorFault> {
        self.kit
            .measure("operators.policy.restrict_source".into(), || {
                self.inner.restrict_source(entry, source, keys, policy)
            })
    }
}

/// Instrument a set session independently of an input resolver borrowing the same frame.
struct SetTrace<T> {
    /// Execution supplied by the selected worker.
    inner: T,
    /// Recorder chosen by the replay.
    kit: RecordingKit,
}
/// Installed policy for the currently active set session.
type Sets<P> = <<P as ExecutionPoliciesServicePort>::Scans as ScanBindingsServicePort>::Sets;
impl<P: ExecutionPoliciesServicePort> OrderedSetsBindingServicePort for Trace<P> {
    type Outputs = <Sets<P> as OrderedSetsBindingServicePort>::Outputs;
    fn outputs(&self) -> &Self::Outputs {
        self.inner.scans().sets().outputs()
    }
    type Policy = Self;
    fn set_policy(&self) -> &Self::Policy {
        self
    }
    type Session<'scan, 'frame, D, S, PIn, R>
        = SetTrace<<Sets<P> as OrderedSetsBindingServicePort>::Session<'scan, 'frame, D, S, PIn, R>>
    where
        Self: 'scan,
        'frame: 'scan,
        D: 'frame,
        S: Tables + 'frame,
        PIn: PlanInputsServicePort<S> + 'frame,
        R: FileResourcesServicePort + 'frame;
}
/// Borrow the same worker policy when opening each session.
type SetPolicy<P> = <Sets<P> as OrderedSetsBindingServicePort>::Policy;
impl<'a, P: ExecutionPoliciesServicePort + 'a, F, T> From<(&'a Trace<P>, &'a mut F)> for SetTrace<T>
where
    T: From<(&'a SetPolicy<P>, &'a mut F)>,
{
    fn from((worker, frame): (&'a Trace<P>, &'a mut F)) -> Self {
        Self {
            inner: worker.kit.measure("operators.policy.bind_sets".into(), || {
                T::from((worker.inner.scans().sets().set_policy(), frame))
            }),
            kit: worker.kit.clone(),
        }
    }
}

impl<'scope, 'frame, S: Tables, T: OrderedSetsServicePort<'scope, 'frame, S>>
    OrderedSetsServicePort<'scope, 'frame, S> for SetTrace<T>
{
    type Union<'inputs, 'table>
        = UnionTrace<'inputs, T::Union<'inputs, 'table>>
    where
        Self: 'inputs,
        'table: 'inputs,
        S: 'table;

    fn finish_antijoin(
        &mut self,
        node: &BoundNode,
        arguments: &AntijoinArguments,
        left: &S::Reader<'_>,
        right: &S::Reader<'_>,
        access: RightAccess<'_, S::Table>,
    ) -> Result<(), OperatorFault> {
        self.kit
            .measure_result("operators.policy.finish_antijoin".into(), || {
                self.inner
                    .finish_antijoin(node, arguments, left, right, access)
            })
    }
    fn membership(
        &mut self,
        step: &PreparedStep,
        left: &S::Reader<'_>,
        right: &S::Reader<'_>,
        expected: RowHit,
    ) -> Result<(), OperatorFault> {
        self.kit
            .measure_result("operators.policy.membership".into(), || {
                self.inner.membership(step, left, right, expected)
            })
    }
    fn run_paired<'a>(
        &mut self,
        node: &BoundNode,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault> {
        self.kit
            .measure_result("operators.policy.run_paired".into(), || {
                self.inner.run_paired(node, left, right)
            })
    }
    fn as_of<'a>(
        &mut self,
        node: &BoundNode,
        arguments: &AsOfArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault> {
        self.kit
            .measure_result("operators.policy.as_of".into(), || {
                self.inner.as_of(node, arguments, left, right)
            })
    }
    fn ordered_match<'a>(
        &mut self,
        node: &BoundNode,
        arguments: &OrderedMatchArguments,
        left: &S::Reader<'a>,
        right: &S::Reader<'a>,
    ) -> Result<(), OperatorFault> {
        self.kit
            .measure_result("operators.policy.ordered_match".into(), || {
                self.inner.ordered_match(node, arguments, left, right)
            })
    }
    fn rows(&mut self, step: &PreparedStep) -> Result<(), OperatorFault> {
        self.kit
            .measure_result("operators.policy.rows".into(), || self.inner.rows(step))
    }
    fn finish_anti_owned(
        &mut self,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Reader<'_>,
        owned: S::Table,
    ) -> Result<(), OperatorFault> {
        self.kit
            .measure_result("operators.policy.finish_anti_owned".into(), || {
                self.inner.finish_anti_owned(node, args, left, owned)
            })
    }
}
impl<P: ExecutionPoliciesServicePort> SelectOrderServicePort for Trace<P> {
    fn partner_ordinal(&self, probe: &ProbeMark) -> SourceOrdinal {
        self.kit
            .measure("operators.policy.partner_ordinal".into(), || {
                self.inner.order().partner_ordinal(probe)
            })
    }
    fn kept_ordinal(&self, partner: SourceOrdinal) -> SourceOrdinal {
        self.kit
            .measure("operators.policy.kept_ordinal".into(), || {
                self.inner.order().kept_ordinal(partner)
            })
    }
    fn order_pair_readers<R>(&self, partner: SourceOrdinal, kept: R, matched: R) -> [R; 2] {
        self.kit
            .measure("operators.policy.order_pair_readers".into(), || {
                self.inner
                    .order()
                    .order_pair_readers(partner, kept, matched)
            })
    }
    fn choose_pair_partner(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        fills: &FxHashSet<RelationInput>,
        condition: BoundCondition<'_>,
        probe: &ProbeMark,
    ) -> SourceOrdinal {
        self.kit
            .measure("operators.policy.choose_pair_partner".into(), || {
                self.inner
                    .order()
                    .choose_pair_partner(program, node, fills, condition, probe)
            })
    }
    fn choose_paired_first(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        fills: &FxHashSet<RelationInput>,
    ) -> SourceOrdinal {
        self.kit
            .measure("operators.policy.choose_paired_first".into(), || {
                self.inner.order().choose_paired_first(program, node, fills)
            })
    }
}
impl<T: SelectionAccessServicePort> SelectionAccessServicePort for Trace<T> {
    fn build_selection(
        &self,
        source: CandidateSource,
        admission: PredicateAdmission,
    ) -> AccessPath {
        self.kit
            .measure("operators.policy.build_selection".into(), || {
                self.inner.build_selection(source, admission)
            })
    }
}
impl<T: SelectUniquenessServicePort> SelectUniquenessServicePort for Trace<T> {
    fn select_multiplicity(&self, facts: ProjectionFacts) -> RowDelivery {
        self.kit
            .measure("operators.policy.select_multiplicity".into(), || {
                self.inner.select_multiplicity(facts)
            })
    }
}

/// Trace physical dispatch only in workflows with explicit call expectations.
pub(crate) fn workflow<Tree, Words>(
    kit: RecordingKit,
    tree: &Tree,
    dictionaries: Words,
) -> Services<
    impl KernelPrepareServicePort + use<Tree, Words>,
    impl RunServicePort<Store> + use<Tree, Words>,
    impl LogicalProgramServicePort + use<Tree, Words>,
>
where
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    fixtures::configured(
        kit.clone(),
        builder::prefix(kit.clone(), tree),
        kernels(dictionaries, kit.clone(), kit),
    )
}
/// Record only the outer policy dispatch while verifying a complete graph.
pub(crate) fn policy_services<Tree, Words>(
    kit: RecordingKit,
    tree: &Tree,
    dictionaries: Words,
) -> Services<
    impl KernelPrepareServicePort + use<Tree, Words>,
    impl RunServicePort<Store> + use<Tree, Words>,
    impl LogicalProgramServicePort + use<Tree, Words>,
>
where
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    let kernels = kernels(dictionaries, Off, kit.clone());
    let stops = stops::observed(
        builder::prefix(Off, tree),
        kernels.selected_functions().clone(),
        kit.clone(),
    );
    fixtures::with_stops(Off, DirectKernel(kernels, kit), stops)
}
/// Trace the probe and twelve set operations in the heavy graph.
pub(crate) struct OrderedPolicies;
impl PartitionCase for OrderedPolicies {
    const OPERATION: OperationId = OperationId::new("policy.ordered");
    type Observer = RecordingKit;
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
    const GRAPH: PartitionGraph = PartitionGraph::Ordered;
}
/// Trace the owned and borrowed relations used during antijoin unwinding.
pub(crate) struct NestedPolicies;
impl PartitionCase for NestedPolicies {
    const OPERATION: OperationId = OperationId::new("policy.nested");
    type Observer = RecordingKit;
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
    const GRAPH: PartitionGraph = PartitionGraph::Nested;
}
/// Restore the captured input, worker and independent row oracle for this service.
pub(crate) struct ActiveKernelReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for ActiveKernelReplay
{
    const OPERATION: OperationId = OperationId::new("kernel.active");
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
        let recorder = kit.at_point("ryo_operators::active_kernel::service::kernel");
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

impl<T: BindingWordsServicePort> BindingWordsServicePort for Trace<T> {
    type Words = T::Words;
    fn literals(&self) -> &Self::Words {
        self.inner.literals()
    }
}
impl<T: BindingServicePort> BindingServicePort for Trace<T> {
    fn bind_select_step(
        &self,
        binder: &mut SelectBinder<'_>,
        reply: BindingReply,
        shapes: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<SelectBindStep, OperatorFault> {
        self.kit
            .measure_result("operators.policy.bind_select_step".into(), || {
                self.inner.bind_select_step(binder, reply, shapes, symbols)
            })
    }
}

/// Record keyed probe operations of the selected native strategy.
struct TracedProbe<'a, T> {
    /// Native probe selected by the worker.
    inner: T,
    /// Workflow observer retained for this probe.
    kit: &'a RecordingKit,
}
impl<W: ExecutionPoliciesServicePort> NativeKeyedServicePort for Trace<W> {
    type Kit = <W::Native as NativeKeyedServicePort>::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.native().observer()
    }
    type Probe<'a, 'p, D, S, P, R>
        = TracedProbe<'a, <W::Native as NativeKeyedServicePort>::Probe<'a, 'p, D, S, P, R>>
    where
        Self: 'a,
        'p: 'a,
        D: 'p,
        S: Tables + 'p,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}
impl<
    'a,
    'p,
    W: ExecutionPoliciesServicePort,
    D,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
> From<(&'a Trace<W>, &'a mut Evaluation<'p, D, S, P, R>)>
    for TracedProbe<'a, <W::Native as NativeKeyedServicePort>::Probe<'a, 'p, D, S, P, R>>
{
    fn from((worker, run): (&'a Trace<W>, &'a mut Evaluation<'p, D, S, P, R>)) -> Self {
        Self {
            inner: (worker.inner.native(), run).into(),
            kit: &worker.kit,
        }
    }
}
impl<S: Tables, T: NativeProbeServicePort<S>> NativeProbeServicePort<S> for TracedProbe<'_, T> {
    fn select_bucket<'t>(
        self,
        ordinal: SourceOrdinal,
        condition: BoundCondition<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<BucketedScan<S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        let point = "operators.policy.select_bucket".into();
        self.kit.measure(point, || {
            let result = self.inner.select_bucket(ordinal, condition, slot);
            let outcome = match &result {
                Ok(BucketedScan::Matched(_)) => "Matched",
                Ok(BucketedScan::Empty) => "Empty",
                Ok(BucketedScan::Declined) => "Declined",
                Err(_) => "Failed",
            };
            self.kit.outcome(point, outcome.into());
            result
        })
    }
    fn partner<'t>(
        self,
        condition: BoundCondition<'_>,
        partner: SourceOrdinal,
        driving: &S::Reader<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<NativePartner<S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        let point = "operators.policy.partner".into();
        self.kit.measure(point, || {
            let result = self.inner.partner(condition, partner, driving, slot);
            let outcome = match &result {
                Ok(NativePartner::Matched(_)) => "Matched",
                Ok(NativePartner::Empty) => "Empty",
                Ok(NativePartner::Declined) => "Declined",
                Err(_) => "Failed",
            };
            self.kit.outcome(point, outcome.into());
            result
        })
    }
}
impl<W: ExecutionPoliciesServicePort> InputsServicePort for Trace<W> {
    type Kit = <W::Resolver as InputsServicePort>::Kit;
    fn observer(&self) -> &Self::Kit {
        self.inner.resolver().observer()
    }
    type Reader<'a, 'p, D, S, P, R>
        = Trace<<W::Resolver as InputsServicePort>::Reader<'a, 'p, D, S, P, R>>
    where
        Self: 'a,
        'p: 'a,
        D: 'p,
        S: Tables + 'p,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}
impl<
    'a,
    'p: 'a,
    D: 'p,
    S: Tables + 'p,
    P: PlanInputsServicePort<S> + 'p,
    R: FileResourcesServicePort + 'p,
    W: ExecutionPoliciesServicePort,
> From<(&'a Trace<W>, &'a mut Evaluation<'p, D, S, P, R>)>
    for Trace<<W::Resolver as InputsServicePort>::Reader<'a, 'p, D, S, P, R>>
{
    fn from((worker, run): (&'a Trace<W>, &'a mut Evaluation<'p, D, S, P, R>)) -> Self {
        Self {
            inner: (worker.inner.resolver(), run).into(),
            kit: worker.kit.clone(),
        }
    }
}
impl<'p, S: Tables, T: InputReaderServicePort<'p, S>> InputReaderServicePort<'p, S> for Trace<T> {
    fn resolve_input<'t>(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<ResolvedInput<'p, S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        let point = "operators.policy.resolve_input".into();
        self.kit.measure(point, || {
            let result = self.inner.resolve_input(owner, ordinal, slot);
            let outcome = match &result {
                Ok(ResolvedInput::Ready(_)) => "Ready",
                Ok(ResolvedInput::Node(_)) => "Node",
                Ok(ResolvedInput::Fact(_)) => "Fact",
                Err(_) => "Failed",
            };
            self.kit.outcome(point, outcome.into());
            result
        })
    }
    fn open_node_input<'t>(
        &mut self,
        owner: PlanNodeId,
        ordinal: SourceOrdinal,
        producer: PlanNodeId,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<S::Reader<'t>, OperatorFault>
    where
        S: 't,
    {
        self.kit
            .measure_result("operators.policy.open_node_input".into(), || {
                self.inner.open_node_input(owner, ordinal, producer, slot)
            })
    }
}

/// Keep the replay observer alongside the union chosen by the wrapped session.
struct UnionTrace<'a, U> {
    /// Union selected by the traced session.
    inner: U,
    /// Recorder retained for this publication.
    kit: &'a RecordingKit,
}
impl<'a, T, R, U> From<(&'a mut SetTrace<T>, &'a [UnionSource<R>])> for UnionTrace<'a, U>
where
    U: From<(&'a mut T, &'a [UnionSource<R>])>,
{
    fn from((sets, sources): (&'a mut SetTrace<T>, &'a [UnionSource<R>])) -> Self {
        Self {
            inner: U::from((&mut sets.inner, sources)),
            kit: &sets.kit,
        }
    }
}
impl<U: OrderedUnionServicePort> OrderedUnionServicePort for UnionTrace<'_, U> {
    fn union_many(self, node: &BoundNode, step: &PreparedStep) -> Result<(), OperatorFault> {
        self.kit
            .measure_result("operators.policy.union_many".into(), || {
                self.inner.union_many(node, step)
            })
    }
}
