//! Replay active kernel entry and the policy loans used to dispatch captured operations.
use super::run_driver::DirectKernel;
use super::stops;
use super::worker::{self, Scan};
use crate::fixtures::{self, Oracle, Services};
use crate::run_factory::{self as factory, Work};
use crate::tables::{Store, TestTable};
use instrumentation::{Instruments, Off};
use op::compare::concepts::binding::interface::BindingServicePort;
use op::compare::concepts::binding::schema::{BindingReply, SelectBindStep, SelectBinder};
use op::compare::concepts::binding_words::interface::BindingWordsServicePort;
use op::file_resources::interface::FileResourcesServicePort;
use op::kernel_prepare::{interface::KernelPrepareServicePort, types::PreparedStep};
use op::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use op::kernels::concepts::ordered_sets::{interface::OrderedSetsServicePort, types::RightAccess};
use op::kernels::concepts::ordered_sets_binding::interface::{
    OrderedAlignedSetsServicePort, OrderedAntiOwnedServicePort, OrderedPairSetsServicePort,
    OrderedSetsBindingServicePort, OrderedUnionServicePort,
};
use op::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use op::kernels::concepts::partition_binding::schema::{
    PartitionEntry, PartitionLookup, SlotAvailability,
};
use op::kernels::concepts::partition_filter::interface::PartitionFilterServicePort;
use op::kernels::concepts::partition_probe::interface::PartitionProbeServicePort;
use op::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort;
use op::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use op::kernels::concepts::select_order::interface::SelectOrderServicePort;
use op::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use op::kernels::concepts::select_uniqueness::types::{ProjectionFacts, RowDelivery};
use op::kernels::concepts::selection_access::interface::SelectionAccessServicePort;
use op::kernels::concepts::selection_access::types::{
    AccessPath, CandidateSource, PredicateAdmission,
};
use op::kernels::concepts::step_policies::interface::StepPoliciesServicePort;
use op::kernels::concepts::{axis, band};
use op::kernels::interface::KernelsServicePort;
use op::kernels::types::{BoundCondition, Evaluation};
use op::operands::types::{NullKeyPolicy, ProbeMark};
use op::operator_catalog::concepts::operator_bindings;
use op::operator_catalog::errors::OperatorFault;
use op::operator_catalog::types::{AntijoinArguments, AsOfArguments, OrderedMatchArguments};
use op::plan_inputs::interface::PlanInputsServicePort;
use op::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use op::prepare::types::{BoundNode, PreparedProgram};
use op::run::concepts::input_reader::interface::InputReaderServicePort;
use op::run::concepts::inputs::{interface::InputsServicePort, types::ResolvedInput};
use op::run::concepts::native_keyed::interface::{
    NativeKeyedServicePort, NativePartnerProbeServicePort,
};
use op::run::concepts::native_keyed::schema::{BucketedScan, NativePartner};
use op::run::concepts::native_probe::interface::NativeProbeServicePort;
use op::run::concepts::writers;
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
struct Trace<T>(T, RecordingKit);
impl<T> Trace<T> {
    /// Record one policy call under `point`.
    fn call<R>(&self, point: &'static str, call: impl FnOnce() -> R) -> R {
        self.1.measure(point.into(), call)
    }
}
/// Record one fallible probe call and classify its outcome label.
fn trace_outcome<T, E>(
    kit: &RecordingKit,
    point: &'static str,
    call: impl FnOnce() -> Result<T, E>,
    label: impl FnOnce(&T) -> &'static str,
) -> Result<T, E> {
    kit.measure(point.into(), || {
        let result = call();
        let outcome = result.as_ref().map_or("Failed", label);
        kit.outcome(point.into(), outcome.into());
        result
    })
}
/// Restore the same kernel choices while recording which policies each worker requests.
fn kernels(
    words: impl InternServicePort,
    services: impl Instruments,
    kit: RecordingKit,
) -> impl KernelsServicePort<Store, Selection: ScalarSelectionServicePort + Clone + Send + Sync> {
    let bands = Scan(band::factory::new(services.clone()), kit.clone());
    let policies = factory::execution_with_scans(
        services.clone(),
        Scan(factory::unary(services.clone(), words.clone()), kit.clone()),
        Scan(writers::factory::new(services.clone()), kit.clone()),
        worker::paired(services.clone(), kit.clone()),
        Scan(axis::factory::new(services.clone()), kit.clone()),
        Scan(
            op::kernels::concepts::selection_scan::factory::new(
                services.clone(),
                bands,
                op::kernels::concepts::band_paths::factory::new(services.clone()),
                op::operator_catalog::concepts::candidate_cursor::factory::new(services.clone()),
                op::kernels::concepts::flat_eval::factory::new(services.clone()),
            ),
            kit.clone(),
        ),
    );
    factory::configured_kernels(
        operator_bindings::factory::new(services.clone()),
        Trace(
            op::compare::concepts::binding::factory::new(services.clone(), words),
            kit.clone(),
        ),
        services.clone(),
        Trace(
            op::kernels::concepts::selection_access::factory::new(services.clone()),
            kit.clone(),
        ),
        Trace(
            op::kernels::concepts::select_uniqueness::factory::new(services),
            kit.clone(),
        ),
        Trace(policies, kit),
    )
}
impl<P: ExecutionPoliciesServicePort> ExecutionPoliciesServicePort for Trace<P> {
    type Execution = P::Execution;
    fn execution(&self) -> &Self::Execution {
        self.0.execution()
    }
}
impl<P: ExecutionPoliciesServicePort> StepPoliciesServicePort for Trace<P> {
    type Evaluator = P::Evaluator;
    fn evaluator(&self) -> &Self::Evaluator {
        self.0.evaluator()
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
    type Activation = P::Activation;
    fn activation(&self) -> &Self::Activation {
        self.0.activation()
    }
    type Standard = P::Standard;
    fn standard_dispatch(&self) -> &Self::Standard {
        self.0.standard_dispatch()
    }
    type Restricted = P::Restricted;
    fn restricted(&self) -> &Self::Restricted {
        self.0.restricted()
    }
    type Paths = P::Paths;
    fn paths(&self) -> &Self::Paths {
        self.0.paths()
    }
    type Seeded = P::Seeded;
    fn seeded(&self) -> &Self::Seeded {
        self.0.seeded()
    }
}
impl<P: ExecutionPoliciesServicePort> PhysicalBindingsServicePort for Trace<P> {
    type Scans = Self;
    fn scans(&self) -> &Self::Scans {
        self
    }
    type Writers = P::Writers;
    fn writers(&self) -> &Self::Writers {
        self.call("operators.policy.writers", || self.0.writers())
    }
}
impl<P: ExecutionPoliciesServicePort> ScanBindingsServicePort for Trace<P> {
    type Ordered = <P::Scans as ScanBindingsServicePort>::Ordered;
    fn ordered(&self) -> &Self::Ordered {
        self.0.scans().ordered()
    }
    type Worklist = <P::Scans as ScanBindingsServicePort>::Worklist;
    fn worklist(&self) -> &Self::Worklist {
        self.0.scans().worklist()
    }
    type Axis = <P::Scans as ScanBindingsServicePort>::Axis;
    fn hierarchy(&self) -> &Self::Axis {
        self.call("operators.policy.hierarchy", || self.0.scans().hierarchy())
    }
    type Unary = <P::Scans as ScanBindingsServicePort>::Unary;
    fn single_source(&self) -> &Self::Unary {
        self.call("operators.policy.single_source", || {
            self.0.scans().single_source()
        })
    }
    type Paired = <P::Scans as ScanBindingsServicePort>::Paired;
    fn paired_columns(&self) -> &Self::Paired {
        self.call("operators.policy.paired_columns", || {
            self.0.scans().paired_columns()
        })
    }
    type Sets = Self;
    fn sets(&self) -> &Self::Sets {
        self
    }
    type Keyed = <P::Scans as ScanBindingsServicePort>::Keyed;
    fn keyed(&self) -> &Self::Keyed {
        self.0.scans().keyed()
    }
    type Partitions = Self;
    fn partitions(&self) -> &Self::Partitions {
        self
    }
    type Selection = <P::Scans as ScanBindingsServicePort>::Selection;
    fn selection(&self) -> &Self::Selection {
        self.call("operators.policy.selection", || self.0.scans().selection())
    }
}

/// Policy chosen by the workload before its dispatch points are observed.
type Partitions<P> =
    <<P as PhysicalBindingsServicePort>::Scans as ScanBindingsServicePort>::Partitions;
impl<P: ExecutionPoliciesServicePort> PartitionBindingServicePort for Trace<P> {
    type Kit = <Partitions<P> as PartitionBindingServicePort>::Kit;
    fn observer(&self) -> &Self::Kit {
        self.0.scans().partitions().observer()
    }
    type Probe<'a, S>
        = Trace<<Partitions<P> as PartitionBindingServicePort>::Probe<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a;
    type Filter<'a, 'r, S>
        = Trace<<Partitions<P> as PartitionBindingServicePort>::Filter<'a, 'r, S>>
    where
        Self: 'a,
        S: Tables + 'a + 'r,
        'r: 'a;
}
impl<'a, P: ExecutionPoliciesServicePort, S: Tables> From<(&'a Trace<P>, &'a FileBuffers<S>)>
    for Trace<<Partitions<P> as PartitionBindingServicePort>::Probe<'a, S>>
{
    fn from((policy, frame): (&'a Trace<P>, &'a FileBuffers<S>)) -> Self {
        Self(
            (policy.0.scans().partitions(), frame).into(),
            policy.1.clone(),
        )
    }
}
impl<'a, P: ExecutionPoliciesServicePort, A, B, T> From<(&'a Trace<P>, A, B)> for Trace<T>
where
    T: From<(&'a Partitions<P>, A, B)>,
{
    fn from((policy, frame, reader): (&'a Trace<P>, A, B)) -> Self {
        Self(
            (policy.0.scans().partitions(), frame, reader).into(),
            policy.1.clone(),
        )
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
        self.call("operators.policy.partition_lookup", || {
            self.0
                .lookup(program, phase, target_id, target_col, driver_rows)
        })
    }
    fn slots(&self, nodes: &[PlanNodeId]) -> SlotAvailability {
        self.call("operators.policy.partition_slots", || self.0.slots(nodes))
    }
}
impl<S: Tables, T: PartitionFilterServicePort<S>> PartitionFilterServicePort<S> for Trace<T> {
    fn restrict_source(
        &mut self,
        entry: &PartitionEntry<'_>,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<NodeTable<S::Table>, OperatorFault> {
        self.1
            .measure("operators.policy.restrict_source".into(), || {
                self.0.restrict_source(entry, keys, policy)
            })
    }
}

/// Instrument a set session independently of an input resolver borrowing the same frame.
struct SetTrace<T>(T, RecordingKit);
impl<T> SetTrace<T> {
    /// Record one fallible set-session call under `point`.
    fn run<R, E>(
        &mut self,
        point: &'static str,
        call: impl FnOnce(&mut T) -> Result<R, E>,
    ) -> Result<R, E> {
        self.1.measure_result(point.into(), || call(&mut self.0))
    }
}
/// Installed policy for the currently active set session.
type Sets<P> = <<P as PhysicalBindingsServicePort>::Scans as ScanBindingsServicePort>::Sets;
impl<P: ExecutionPoliciesServicePort> OrderedSetsBindingServicePort for Trace<P> {
    type Outputs = <Sets<P> as OrderedSetsBindingServicePort>::Outputs;
    fn outputs(&self) -> &Self::Outputs {
        self.0.scans().sets().outputs()
    }
    type Policy = Self;
    fn set_policy(&self) -> &Self::Policy {
        self
    }
    type Session<'s, 'f, D, S, PIn, R>
        = SetTrace<<Sets<P> as OrderedSetsBindingServicePort>::Session<'s, 'f, D, S, PIn, R>>
    where
        Self: 's,
        'f: 's,
        D: 'f,
        S: Tables + 'f,
        PIn: PlanInputsServicePort<S> + 'f,
        R: FileResourcesServicePort + 'f;
    type PairSession<'s, 'f, 'l, 'r, D, S, PIn, R>
        = SetTrace<
        <Sets<P> as OrderedSetsBindingServicePort>::PairSession<'s, 'f, 'l, 'r, D, S, PIn, R>,
    >
    where
        Self: 's,
        'f: 's,
        'l: 's,
        'r: 's,
        D: 'f,
        S: Tables + 'f + 'l + 'r,
        PIn: PlanInputsServicePort<S> + 'f,
        R: FileResourcesServicePort + 'f;
    type AlignedSession<'s, 'f, 'a, D, S, PIn, R>
        = SetTrace<
        <Sets<P> as OrderedSetsBindingServicePort>::AlignedSession<'s, 'f, 'a, D, S, PIn, R>,
    >
    where
        Self: 's,
        'f: 's,
        'a: 's,
        D: 'f,
        S: Tables + 'f + 'a,
        PIn: PlanInputsServicePort<S> + 'f,
        R: FileResourcesServicePort + 'f;
    type AntiOwnedSession<'s, 'f, 'l, D, S, PIn, R>
        = SetTrace<
        <Sets<P> as OrderedSetsBindingServicePort>::AntiOwnedSession<'s, 'f, 'l, D, S, PIn, R>,
    >
    where
        Self: 's,
        'f: 's,
        'l: 's,
        D: 'f,
        S: Tables + 'f + 'l,
        PIn: PlanInputsServicePort<S> + 'f,
        R: FileResourcesServicePort + 'f;
    type UnionSession<'s, 'f, 't, D, S, PIn, R>
        =
        SetTrace<<Sets<P> as OrderedSetsBindingServicePort>::UnionSession<'s, 'f, 't, D, S, PIn, R>>
    where
        Self: 's,
        't: 's,
        'f: 's,
        D: 'f,
        S: Tables + 'f + 't,
        PIn: PlanInputsServicePort<S> + 'f,
        R: FileResourcesServicePort + 'f;
}
/// Borrow the same worker policy when opening each session.
type SetPolicy<P> = <Sets<P> as OrderedSetsBindingServicePort>::Policy;
impl<'a, P: ExecutionPoliciesServicePort + 'a, F, T> From<(&'a Trace<P>, F)> for SetTrace<T>
where
    T: From<(&'a SetPolicy<P>, F)>,
{
    fn from((worker, frame): (&'a Trace<P>, F)) -> Self {
        Self(
            worker.1.measure("operators.policy.bind_sets".into(), || {
                T::from((worker.0.scans().sets().set_policy(), frame))
            }),
            worker.1.clone(),
        )
    }
}

impl<'scope, 'frame, S: Tables, T: OrderedSetsServicePort<'scope, 'frame, S>>
    OrderedSetsServicePort<'scope, 'frame, S> for SetTrace<T>
{
    fn rows(&mut self, step: &PreparedStep) -> Result<(), OperatorFault> {
        self.run("operators.policy.rows", |inner| inner.rows(step))
    }
}
impl<S: Tables, T: OrderedPairSetsServicePort<S>> OrderedPairSetsServicePort<S> for SetTrace<T> {
    fn finish_antijoin(
        &mut self,
        node: &BoundNode,
        arguments: &AntijoinArguments,
        access: RightAccess<'_, S::Table>,
    ) -> Result<(), OperatorFault> {
        self.run("operators.policy.finish_antijoin", |inner| {
            inner.finish_antijoin(node, arguments, access)
        })
    }
    fn membership(&mut self, step: &PreparedStep, expected: RowHit) -> Result<(), OperatorFault> {
        self.run("operators.policy.membership", |inner| {
            inner.membership(step, expected)
        })
    }
}
impl<S: Tables, T: OrderedAlignedSetsServicePort<S>> OrderedAlignedSetsServicePort<S>
    for SetTrace<T>
{
    fn run_paired(&mut self, node: &BoundNode) -> Result<(), OperatorFault> {
        self.run("operators.policy.run_paired", |inner| {
            inner.run_paired(node)
        })
    }
    fn as_of(&mut self, node: &BoundNode, arguments: &AsOfArguments) -> Result<(), OperatorFault> {
        self.run("operators.policy.as_of", |inner| {
            inner.as_of(node, arguments)
        })
    }
    fn ordered_match(
        &mut self,
        node: &BoundNode,
        arguments: &OrderedMatchArguments,
    ) -> Result<(), OperatorFault> {
        self.run("operators.policy.ordered_match", |inner| {
            inner.ordered_match(node, arguments)
        })
    }
}
impl<S: Tables, T: OrderedAntiOwnedServicePort<S>> OrderedAntiOwnedServicePort<S> for SetTrace<T> {
    fn finish_anti_owned(
        &mut self,
        node: &BoundNode,
        args: &AntijoinArguments,
        owned: S::Table,
    ) -> Result<(), OperatorFault> {
        self.run("operators.policy.finish_anti_owned", |inner| {
            inner.finish_anti_owned(node, args, owned)
        })
    }
}
impl<P: ExecutionPoliciesServicePort> SelectOrderServicePort for Trace<P> {
    fn partner_ordinal(&self, probe: &ProbeMark) -> SourceOrdinal {
        self.call("operators.policy.partner_ordinal", || {
            self.0.order().partner_ordinal(probe)
        })
    }
    fn kept_ordinal(&self, partner: SourceOrdinal) -> SourceOrdinal {
        self.call("operators.policy.kept_ordinal", || {
            self.0.order().kept_ordinal(partner)
        })
    }
    fn order_pair_readers<R>(&self, partner: SourceOrdinal, kept: R, matched: R) -> [R; 2] {
        self.call("operators.policy.order_pair_readers", || {
            self.0.order().order_pair_readers(partner, kept, matched)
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
        self.call("operators.policy.choose_pair_partner", || {
            self.0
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
        self.call("operators.policy.choose_paired_first", || {
            self.0.order().choose_paired_first(program, node, fills)
        })
    }
}
impl<T: SelectionAccessServicePort> SelectionAccessServicePort for Trace<T> {
    fn build_selection(
        &self,
        source: CandidateSource,
        admission: PredicateAdmission,
    ) -> AccessPath {
        self.call("operators.policy.build_selection", || {
            self.0.build_selection(source, admission)
        })
    }
}
impl<T: SelectUniquenessServicePort> SelectUniquenessServicePort for Trace<T> {
    fn select_multiplicity(&self, facts: ProjectionFacts) -> RowDelivery {
        self.call("operators.policy.select_multiplicity", || {
            self.0.select_multiplicity(facts)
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
        factory::prefix(kit.clone(), tree),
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
        factory::prefix(Off, tree),
        kernels.selected_functions().clone(),
        kit.clone(),
    );
    fixtures::with_stops(Off, DirectKernel(kernels, kit), stops)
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
        factory::execute(state)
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
        self.0.literals()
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
        self.1
            .measure_result("operators.policy.bind_select_step".into(), || {
                self.0.bind_select_step(binder, reply, shapes, symbols)
            })
    }
}

/// Record keyed probe operations of the selected native strategy.
struct TracedProbe<'a, T>(T, &'a RecordingKit);
impl<W: ExecutionPoliciesServicePort> NativeKeyedServicePort for Trace<W> {
    type Kit = <W::Native as NativeKeyedServicePort>::Kit;
    fn observer(&self) -> &Self::Kit {
        self.0.native().observer()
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
    type PartnerProbe<'a, 'p, 'd, D, S, P, R>
        =
        TracedProbe<'a, <W::Native as NativeKeyedServicePort>::PartnerProbe<'a, 'p, 'd, D, S, P, R>>
    where
        Self: 'a,
        'p: 'a,
        'd: 'a,
        D: 'p,
        S: Tables + 'p + 'd,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}
impl<'a, W: ExecutionPoliciesServicePort, A, T> From<(&'a Trace<W>, A)> for TracedProbe<'a, T>
where
    T: From<(&'a W::Native, A)>,
{
    fn from((worker, run): (&'a Trace<W>, A)) -> Self {
        Self((worker.0.native(), run).into(), &worker.1)
    }
}
impl<'a, W: ExecutionPoliciesServicePort, A, B, T> From<(&'a Trace<W>, A, B)> for TracedProbe<'a, T>
where
    T: From<(&'a W::Native, A, B)>,
{
    fn from((worker, run, driving): (&'a Trace<W>, A, B)) -> Self {
        Self((worker.0.native(), run, driving).into(), &worker.1)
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
        trace_outcome(
            self.1,
            "operators.policy.select_bucket",
            || self.0.select_bucket(ordinal, condition, slot),
            |value| match value {
                BucketedScan::Matched(_) => "Matched",
                BucketedScan::Empty => "Empty",
                BucketedScan::Declined => "Declined",
            },
        )
    }
    fn project_keys(
        self,
        target: PlanNodeId,
        ordinal: SourceOrdinal,
        column: ColumnNumber,
        keys: S::DistinctKeys,
    ) -> Result<
        ryo_operators::run::concepts::native_keyed::schema::KeyProbeResult<
            S::Table,
            S::DistinctKeys,
        >,
        OperatorFault,
    > {
        self.0.project_keys(target, ordinal, column, keys)
    }
}
impl<S: Tables, T: NativePartnerProbeServicePort<S>> NativePartnerProbeServicePort<S>
    for TracedProbe<'_, T>
{
    fn partner<'t>(
        self,
        condition: BoundCondition<'_>,
        partner: SourceOrdinal,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<NativePartner<S::Reader<'t>>, OperatorFault>
    where
        S: 't,
    {
        trace_outcome(
            self.1,
            "operators.policy.partner",
            || self.0.partner(condition, partner, slot),
            |value| match value {
                NativePartner::Matched(_) => "Matched",
                NativePartner::Empty => "Empty",
                NativePartner::Declined => "Declined",
            },
        )
    }
}
impl<W: ExecutionPoliciesServicePort> InputsServicePort for Trace<W> {
    type Kit = <W::Resolver as InputsServicePort>::Kit;
    fn observer(&self) -> &Self::Kit {
        self.0.resolver().observer()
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
        Self((worker.0.resolver(), run).into(), worker.1.clone())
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
        trace_outcome(
            &self.1,
            "operators.policy.resolve_input",
            || self.0.resolve_input(owner, ordinal, slot),
            |value| match value {
                ResolvedInput::Ready(_) => "Ready",
                ResolvedInput::Node(_) => "Node",
                ResolvedInput::Fact(_) => "Fact",
            },
        )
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
        self.1
            .measure_result("operators.policy.open_node_input".into(), || {
                self.0.open_node_input(owner, ordinal, producer, slot)
            })
    }
}

impl<U: OrderedUnionServicePort> OrderedUnionServicePort for SetTrace<U> {
    fn union_many(self, node: &BoundNode, step: &PreparedStep) -> Result<(), OperatorFault> {
        self.1
            .measure_result("operators.policy.union_many".into(), || {
                self.0.union_many(node, step)
            })
    }
}
