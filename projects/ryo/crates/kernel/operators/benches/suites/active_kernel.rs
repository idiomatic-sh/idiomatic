//! Replay active kernel entry and the policy loans used to dispatch captured operations.
use super::run::{HistoricalWorkerReplay, PartitionCase, WorkerCase};
use crate::builder;
use crate::builder::Work;
use crate::fixtures::{self, Oracle, PartitionGraph, Services};
use crate::tables::Store;
use crate::tables::TestTable;
use instrumentation::Instruments;
use instrumentation::Off;
use op::compare::types::FunctionItems;
use op::file_resources::interface::FileResourcesServicePort;
use op::kernel_prepare::interface::KernelPrepareServicePort;
use op::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use op::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort;
use op::kernels::concepts::ordered_sets::types::RightAccess;
use op::kernels::concepts::ordered_sets_binding::interface::OrderedSetsBindingServicePort;
use op::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use op::kernels::concepts::select::interface::SelectServicePort;
use op::kernels::concepts::select::types::{AccessPath, Admission, CandidateSource};
use op::kernels::concepts::select_order::interface::SelectOrderServicePort;
use op::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use op::kernels::concepts::select_uniqueness::types::{ProjectionFacts, RowDelivery};
use op::kernels::interface::KernelsServicePort;
use op::kernels::types::PreparedStep;
use op::kernels::types::{BoundCondition, Evaluation};
use op::operands::types::ProbeMark;
use op::operator_catalog::collections::operators::union::types::UnionSource;
use op::operator_catalog::errors::OperatorFault;
use op::operator_catalog::types::AntijoinArguments;
use op::operator_catalog::types::AsOfArguments;
use op::operator_catalog::types::OperatorName;
use op::operator_catalog::types::OrderedMatchArguments;
use op::plan_inputs::interface::PlanInputsServicePort;
use op::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use op::prepare::types::BoundNode;
use op::prepare::types::PreparedProgram;
use op::run::interface::RunServicePort;
use op::run::types::NodeTable;
use op::steps::types::{RelationInput, SourceOrdinal};
use rustc_hash::FxHashSet;
use ryo_operators as op;
use ryo_replay::RecordingKit;
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_replay::{ComponentKit, Suite};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::RowHit;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::marker::PhantomData;
use std::path::Path;

/// Record dispatches across the policy boundary. The isolated suite disables
/// inner spans. In a workflow these timings include the nested production work.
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
) -> impl KernelsServicePort<Store, Selection = FunctionItems> {
    let policies = builder::execution(services.clone(), words.clone());
    builder::configured_kernels(
        words,
        services.clone(),
        Trace {
            inner: op::kernels::concepts::select::factory::new(services.clone()),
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
    type Resolver = P::Resolver;
    fn resolver(&self) -> &Self::Resolver {
        self.inner.resolver()
    }
    type Native = P::Native;
    fn native(&self) -> &Self::Native {
        self.inner.native()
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
    type Selection = <P::Scans as ScanBindingsServicePort>::Selection;
    fn selection(&self) -> &Self::Selection {
        self.kit.measure("operators.policy.selection".into(), || {
            self.inner.scans().selection()
        })
    }
}

impl<P: ExecutionPoliciesServicePort> OrderedSetsBindingServicePort for Trace<P> {
    fn bind_sets<'scan, 'frame, D, S, PIn, R>(
        &'scan self,
        frame: &'scan mut Evaluation<'frame, D, S, PIn, R>,
    ) -> impl OrderedSetsServicePort<'scan, 'frame, S> + 'scan
    where
        S: Tables + 'frame,
        PIn: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        let inner = self.kit.measure("operators.policy.bind_sets".into(), || {
            self.inner.scans().sets().bind_sets(frame)
        });
        Trace {
            inner,
            kit: self.kit.clone(),
        }
    }
}
impl<'scope, 'frame, S: Tables, T: OrderedSetsServicePort<'scope, 'frame, S>>
    OrderedSetsServicePort<'scope, 'frame, S> for Trace<T>
{
    fn union_many(
        &mut self,
        node: &BoundNode,
        step: &PreparedStep,
        sources: &[UnionSource<S::Reader<'_>>],
    ) -> Result<(), OperatorFault> {
        self.kit
            .measure_result("operators.policy.union_many".into(), || {
                self.inner.union_many(node, step, sources)
            })
    }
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
impl<T: SelectServicePort> SelectServicePort for Trace<T> {
    fn build_selection(&self, source: CandidateSource, admission: Admission) -> AccessPath {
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
    fixtures::configured(
        Off,
        builder::prefix(Off, tree),
        kernels(dictionaries, Off, kit),
    )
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
        if capture.operation_count(
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )? != 1
        {
            return Err(fixtures::err("expected a single partition probe"));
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
struct AsOfPolicy;
impl WorkerCase for AsOfPolicy {
    const KIND: OperatorName = OperatorName::AsOf;
    const OPERATION: OperationId = OperationId::new("policy.as-of");
    type Observer = RecordingKit;
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
}
/// Verify the ordered policy chosen on the archived matching pairs.
struct OrderedMatchPolicy;
impl WorkerCase for OrderedMatchPolicy {
    const KIND: OperatorName = OperatorName::OrderedMatch;
    const OPERATION: OperationId = OperationId::new("policy.ordered-match");
    type Observer = RecordingKit;
    fn observer(kit: RecordingKit) -> RecordingKit {
        kit
    }
}
/// Check both ordered dispatches against the complete archived worker answers.
pub(crate) fn paired_policies(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    let bind = |kit| {
        fixtures::bind_scan(
            builder::empty_tree(),
            fixtures::bind_words(kit),
            policy_services,
        )
    };
    suite.run_with::<HistoricalWorkerReplay<AsOfPolicy>, _>(
        &Capture::manifest(&directory.join("as-of")),
        bind,
    )?;
    suite.run_with::<HistoricalWorkerReplay<OrderedMatchPolicy>, _>(
        &Capture::manifest(&directory.join("ordered-match")),
        bind,
    )?;
    Ok(())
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
