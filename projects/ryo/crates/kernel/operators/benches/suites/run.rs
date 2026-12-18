//! Construct the run driver and replay worker operations with their recorded inputs.
use super::fact_selection;
use super::run_driver::{PartitionCase, WorkerCase};
use super::snapshot::HistoricalWorkerReplay;
use crate::fixtures::{Invocation, Oracle};
use crate::fixtures::{PartitionGraph, Services};
use crate::run_factory::Work;
use crate::tables::{Store, TestTable};
use crate::{fixtures, run_factory};
use divan::Bencher;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use rustc_hash::FxHashSet;
use ryo_operators as op;
use ryo_operators::file_run::interface::FileSessionServicePort as _;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName,
    prepare::types::PlanInput, run::types::NodeTable,
    scalar_bindings::interface::ScalarBindingsServicePort as _,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::CellWord;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Construct the complete file worker driver.
pub(crate) fn run_new(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = run_factory::kernels(crate::kernel_fixture::symbols(Off), Off);
    let stops = ryo_operators::stops::factory::new(
        ryo_operators::stops::concepts::decision::factory::new(
            run_factory::evaluation(kernels.selected_functions().clone(), &Off),
            ryo_operators::stops::concepts::sets::factory::new(Off),
            Off,
        ),
        run_factory::prefix(Off, &run_factory::empty_tree()),
        &Off,
    );
    bencher
        .with_inputs(|| {
            vec![
                (kernels.clone(), stops.clone());
                fixtures::checked(usize::try_from(size), "bounded growth fixture")
            ]
        })
        .bench_local_refs(|inputs| {
            for (items, stop_policy) in inputs.drain(..) {
                drop(std::hint::black_box(ryo_operators::run::factory::new(
                    ryo_operators::run_driver::factory::new(
                        items,
                        stop_policy,
                        run_factory::evaluator(Off),
                        ryo_operators::fact_selection::factory::new(
                            Off,
                            ryo_operators::write_policy::factory::new,
                        ),
                        Off,
                    ),
                    ryo_operators::frame_owner::factory::new(
                        Store::<false>::default(),
                        Off,
                        ryo_operators::write_policy::factory::new,
                    ),
                    ryo_operators::file_run::factory::new,
                )));
            }
        });
}

/// Evaluate the actual projected file rows and release the previous frame.
pub(crate) fn run_project(bencher: Bencher<'_, '_>, size: u32) {
    super::kernels::measure(bencher, size, OperatorName::Project);
}
/// Cover the excluded-file seam on two actual input partitions.
pub(crate) fn run_as_of_excluding(bencher: Bencher<'_, '_>, size: u32) {
    let mut work = fixtures::checked(
        crate::test_operations::workload(OperatorName::AsOf, size, Off),
        "as-of operands bind",
    );
    bencher.bench_local(|| {
        fixtures::checked(
            work.worker.file()(&mut work.input, &mut work.context).as_of_excluding(
                &work.plan,
                work.node,
                &[1.into()],
            ),
            "excluded-file as-of",
        );
        drop(std::hint::black_box(work.worker.table(work.node)));
        work.worker.ended();
    });
}

/// Run one complete captured invocation and verify its independent row answer.
pub(crate) struct UnionReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for UnionReplay
{
    const OPERATION: OperationId = OperationId::new("union");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        fixtures::prepare(
            file_tree,
            dictionaries.clone(),
            capture,
            kit,
            false,
            <Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_factory::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Restore the materialized inputs of one bound projection or union and isolate its item.
pub(crate) struct BoundItemReplay<const PROJECT: bool>;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    const PROJECT: bool,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for BoundItemReplay<PROJECT>
{
    const OPERATION: OperationId = OperationId::new(if PROJECT {
        "item.project"
    } else {
        "item.union"
    });
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let observer = kit.component();
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        fixtures::prepare(
            file_tree,
            dictionaries.clone(),
            capture,
            observer,
            PROJECT,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_factory::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Measure only the projection of the seeded traversal in a real two-node worker.
struct SeededProjectionReplay;
impl WorkerCase for SeededProjectionReplay {
    const OPERATION: OperationId = OperationId::new("kernel.seeded-projection");
    const KIND: OperatorName = OperatorName::Closure;
    const SEED_CLOSURE: bool = true;
    type Observer = ComponentKit;
    fn observer(kit: RecordingKit) -> ComponentKit {
        kit.at_point("ryo_operators::kernels::concepts::seeded_projection::service::project_seed")
    }
}

/// Each of the six distinct driver origins starts one discovery pass.
struct SeededResetReplay;
impl WorkerCase for SeededResetReplay {
    const OPERATION: OperationId = OperationId::new("kernel.seeded-reset");
    const KIND: OperatorName = OperatorName::Closure;
    const SEED_CLOSURE: bool = true;
    const CALLS: NonZeroU64 =
        NonZeroU64::new(6).expect("the captured closure has six distinct roots");
    type Observer = ResetObserver;
    fn observer(kit: RecordingKit) -> ResetObserver {
        // Destination attempts from the captured edges, including the repeated
        // destination that ends each cycle. Derive retained capacity locally.
        let attempts: [&[u64]; 6] = [
            &[1, 2, 0, 1],
            &[2, 0, 1, 2],
            &[0, 1, 2, 0],
            &[4, 5, 5],
            &[5, 5],
            &[5, 5],
        ];
        // Every origin in this small fixture exercises a dense reset. The first
        // one is empty. Each subsequent one clears the prior set's retained slots.
        // CellWord is the sole field of the private graph vertex.
        let mut seen = FxHashSet::<CellWord>::default();
        let expected = attempts.map(|destinations| {
            let slots = seen.capacity();
            seen.clear();
            for &destination in destinations {
                let _first = seen.insert(CellWord::from(destination));
            }
            MeasurementCount {
                name: "previous_slots".into(),
                value: fixtures::checked(u64::try_from(slots), "six captured destinations fit")
                    .into(),
            }
        });
        ResetObserver {
            timer: kit.at_batch_point(
                "ryo_operators::kernels::concepts::graph_index_binding::service::reset_search",
            ),
            sequence: Arc::new((AtomicUsize::new(0), expected)),
        }
    }
}

/// Validate each production count independently while keeping the fixture portable.
#[derive(Clone)]
struct ResetObserver {
    /// Measure only reset calls in this seeded projection.
    timer: ComponentKit,
    /// Each sample prepares a new worker and sequence. Only its clones share the ordinal.
    sequence: Arc<(AtomicUsize, [MeasurementCount; 6])>,
}
impl Instruments for ResetObserver {
    type Start = <ComponentKit as Instruments>::Start;
    fn enter(&self, point: PointName) -> Self::Start {
        self.timer.enter(point)
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if start.is_some() {
            let index = self.sequence.0.fetch_add(1, Ordering::Relaxed);
            let matches = self
                .sequence
                .1
                .get(index)
                .is_some_and(|expected| counts == [*expected]);
            self.timer.leave(
                start,
                &[MeasurementCount {
                    name: "slot_count_mismatches".into(),
                    value: u64::from(!matches).into(),
                }],
            );
        }
    }
    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.timer.outcome(point, outcome);
    }
}

/// Register worker invocations and their optional nested service spans.
macro_rules! worker_case {
    (@observe $kit:ident)=>{$kit.component()};
    (@observe $kit:ident,$point:literal)=>{$kit.at_point($point)};
    ($suite:ident, $directory:ident; $( ($($parameters:tt)*) ),+ $(,)?) => {
        $(worker_case!($suite, $directory, $($parameters)*);)+
    };
    ($suite:ident, $directory:ident, $case:ident, $kind:ident, $capture:literal) => {
        worker_case!($suite, $directory, $case, $kind, $capture, concat!("item.", $capture));
    };
    ($suite:ident, $directory:ident, $case:ident, $kind:ident, $capture:literal, $operation:expr $(, $point:literal)?) => {
        struct $case;
        impl WorkerCase for $case {
            const OPERATION: OperationId = OperationId::new($operation);
            type Observer = ComponentKit;
            fn observer(kit: RecordingKit) -> ComponentKit {
                worker_case!(@observe kit$(, $point)?)
            }
            const KIND: op::operator_catalog::types::OperatorName = op::operator_catalog::types::OperatorName::$kind;
        }
        $suite.run_with::<HistoricalWorkerReplay<$case>,_>(&Capture::manifest(
            &$directory.join($capture),
        ),|kit|crate::fixtures::bind_scan(crate::run_factory::empty_tree(), crate::fixtures::bind_words(kit), crate::fixtures::services))?;
    };
}

/// Register each selectable native operation with its own checked historical capture.
pub(crate) fn historical_worker_replays(
    suite: &mut Suite,
    directory: &Path,
) -> Result<(), ReplayError> {
    fact_selection::direct_ordered_dfs(suite, directory)?;
    fact_selection::direct_rows(suite, directory)?;
    worker_case!(suite, directory;
        (ExtendReplay, Extend, "extend"),
        (OrderReplay, Order, "order"),
        (SpanBetweenReplay, SpanBetween, "span-between"),
        (SpanBoundsReplay, SpanBounds, "span-bounds"),
        (ReplaceReplay, Replace, "replace"),
        (GroupCountReplay, GroupCount, "group-count"),
        (GroupOrdinalReplay, GroupOrdinal, "group-ordinal"),
        (GroupDigestReplay, GroupDigest, "group-digest"),
        (PrefixesReplay, Prefixes, "prefixes"),
        (
            DispatchReplay,
            Words,
            "words",
            "kernel.dispatch",
            "ryo_operators::kernels::concepts::kernel_execution::service::execute"
        ),
        (
            RunUnaryReplay,
            Words,
            "words",
            "kernel.run-unary",
            "ryo_operators::kernels::concepts::execute::service::run_unary"
        ),
        (
            ExecuteUnaryReplay,
            Words,
            "words",
            "kernel.execute-unary",
            "ryo_operators::kernels::concepts::unary::service::execute_unary"
        ),
        (
            FinishLazyReplay,
            Words,
            "words",
            "run.finish-lazy",
            "ryo_operators::run::concepts::writers::service::finish_lazy"
        ),
        (WordsReplay, Words, "words"),
        (RankReplay, Rank, "rank"),
        (SourceMatchesReplay, SourceMatches, "source-matches"),
        (FitsRenderedReplay, FitsRendered, "fits-rendered"),
        (GroupMinReplay, GroupMin, "group-min"),
        (GroupMaxReplay, GroupMax, "group-max"),
        (
            MatchingRowsReplay,
            Difference,
            "difference",
            "kernel.copy-matching",
            "ryo_operators::operator_catalog::concepts::paired_columns::service::copy_matching"
        ),
        (DifferenceReplay, Difference, "difference"),
        (IntersectionReplay, Intersection, "intersection"),
        (
            AsOfServiceReplay,
            AsOf,
            "as-of",
            "kernel.as-of",
            "ryo_operators::kernels::concepts::ordered_sets_binding::service::as_of"
        ),
        (
            PairedOrderReplay,
            AsOf,
            "as-of",
            "kernel.paired-order",
            "ryo_operators::kernels::concepts::select_order::service::choose_paired_first"
        ),
        (AsOfReplay, AsOf, "as-of"),
        (
            OrderedGroupReplay,
            OrderedMatch,
            "ordered-match",
            "kernel.ordered-groups",
            "ryo_operators::operator_catalog::concepts::ordered_match_groups::service::consume_inputs"
        ),
        (
            OrderedMergeReplay,
            OrderedMatch,
            "ordered-match",
            "kernel.merge-keys",
            "ryo_operators::operator_catalog::concepts::ordered_match_keys::service::merge_keys"
        ),
        (
            ProjectionBindingReplay,
            OrderedMatch,
            "ordered-match",
            "kernel.bind-projection",
            "ryo_operators::operator_catalog::concepts::ordered_match_groups::service::bind_projection"
        ),
        (OrderedMatchReplay, OrderedMatch, "ordered-match"),
        (RowsReplay, Rows, "rows"),
    );
    binding_replays(suite, directory)?;
    recipe_replays(suite, directory)?;
    graph_worker_replays(suite, directory)
}

/// Measure the actual policy lookup or binding, once per recorded worker invocation.
/// These are selection costs. The enclosing item replay measures the operator's work.
/// Both check the same complete historical output, including dictionary spellings.
fn binding_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    worker_case!(suite, directory;
        (
            ExecutionBindingReplay,
            Words,
            "words",
            "kernel.bind-execution",
            "ryo_operators::kernels::service::execution"
        ),
        (
            ScanBindingsServiceReplay,
            RenderSyntax,
            "render-syntax",
            "kernel.unary-policy",
            "ryo_operators::kernels::concepts::scan_bindings::service::single_source"
        ),
        (
            OutputBindingReplay,
            Rows,
            "rows",
            "kernel.bind-output",
            "ryo_operators::operator_catalog::concepts::output_binding::service::output_policy"
        ),
        (
            ExecutionPoliciesServiceReplay,
            GroupMin,
            "group-min",
            "kernel.output-policy",
            "ryo_operators::kernels::concepts::execution_policies::service::writers"
        ),
        (
            BindSetsReplay,
            Difference,
            "difference",
            "kernel.bind-sets",
            "ryo_operators::kernels::concepts::ordered_sets_binding::service::bind_sets"
        ),
        (
            RowGroupsBindingReplay,
            GroupMin,
            "group-min",
            "kernel.row-groups",
            "ryo_operators::kernels::concepts::unary_binding::service::row_groups"
        ),
    );
    Ok(())
}

/// Difference reuses its graph recipe. Source matching installs a private
/// compiled pattern on the fresh worker's first execution.
fn recipe_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    worker_case!(suite, directory;
        (
            CachedRecipeReplay,
            Difference,
            "difference",
            "run.cached-recipe",
            "ryo_operators::run::concepts::worker_recipe::service::cached_recipe"
        ),
        (
            OutputRowsReplay,
            Difference,
            "difference",
            "run.output-rows",
            "ryo_operators::run::concepts::worker_recipe::service::output_rows"
        ),
        (
            ReleaseTemporariesReplay,
            Difference,
            "difference",
            "run.release-temporaries",
            "ryo_operators::run::concepts::worker_recipe::service::release_temporaries"
        ),
        (
            StoreRecipeReplay,
            SourceMatches,
            "source-matches",
            "run.store-recipe",
            "ryo_operators::run::concepts::worker_recipe::service::store_recipe"
        ),
    );
    Ok(())
}

/// All six distinct roots of the historical worklist seed an independent frontier.
struct WorklistFrontierReplay;
impl WorkerCase for WorklistFrontierReplay {
    const OPERATION: OperationId = OperationId::new("kernel.worklist-frontier");
    const KIND: OperatorName = OperatorName::Worklist;
    const CALLS: NonZeroU64 = NonZeroU64::new(6).expect("the captured worklist has six roots");
    type Observer = ComponentKit;
    fn observer(kit: RecordingKit) -> ComponentKit {
        kit.at_batch_point(
            "ryo_operators::operator_catalog::concepts::worklist_traversal::service::start",
        )
    }
}

/// Replay graph traversal and syntax tree operations on their captured inputs.
fn graph_worker_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    fact_selection::graph_loan_replays(suite, directory)?;
    suite.run_with::<HistoricalWorkerReplay<WorklistFrontierReplay>, _>(
        &Capture::manifest(&directory.join("worklist")),
        |kit| {
            fixtures::bind_scan(
                run_factory::empty_tree(),
                fixtures::bind_words(kit),
                fixtures::services,
            )
        },
    )?;
    suite.run_with::<HistoricalWorkerReplay<SeededProjectionReplay>, _>(
        &Capture::manifest(&directory.join("closure")),
        |kit| {
            fixtures::bind_scan(
                run_factory::empty_tree(),
                fixtures::bind_words(kit),
                fixtures::services,
            )
        },
    )?;
    suite.run_with::<HistoricalWorkerReplay<SeededResetReplay>, _>(
        &Capture::manifest(&directory.join("closure")),
        |kit| {
            fixtures::bind_scan(
                run_factory::empty_tree(),
                fixtures::bind_words(kit),
                fixtures::services,
            )
        },
    )?;
    worker_case!(suite, directory;
        (
            ClosureReplay,
            Closure,
            "closure",
            "item.closure",
            "ryo_operators::operator_catalog::collections::operators::closure::item::run"
        ),
        (FollowIndexReplay,Follow,"follow","kernel.follow-index","operators.kernel.closure.adjacency"),
        (ComponentEdgesReplay,Cycles,"cycles","kernel.component-edges","ryo_operators::kernels::concepts::graph_index_binding::service::component_edges"),
        (GraphIndexReplay,Closure,"closure","kernel.graph-index","operators.kernel.closure.adjacency"),
        (GraphReadReplay,Closure,"closure","kernel.graph-read","ryo_operators::kernels::concepts::graph_read_binding::service::read"),
        (CyclesReplay, Cycles, "cycles","item.cycles","ryo_operators::operator_catalog::collections::operators::cycles::item::run"),
        (
            FollowReplay,
            Follow,
            "follow",
            "item.follow",
            "ryo_operators::operator_catalog::collections::operators::follow::item::run"
        ),
        (
            DfsServiceReplay,
            OrderedDfs,
            "ordered-dfs",
            "kernel.ordered-dfs",
            "ryo_operators::kernels::concepts::traversal::service::ordered_dfs"
        ),
        (
            OrderedDfsReplay,
            OrderedDfs,
            "ordered-dfs",
            "item.ordered-dfs",
            "ryo_operators::operator_catalog::collections::operators::ordered_dfs::item::run"
        ),
        (
            OrderedDfsKernelReplay,
            OrderedDfs,
            "ordered-dfs",
            "kernel.write-ordered-dfs",
            "ryo_operators::operator_catalog::concepts::ordered_dfs_kernel::service::write_ordered_dfs"
        ),
        (
            WorklistKernelReplay,
            Worklist,
            "worklist",
            "kernel.write-worklist",
            "ryo_operators::kernels::concepts::worklist_kernel::service::write_worklist"
        ),
        (
            WorklistLatticeReplay,
            Worklist,
            "worklist",
            "kernel.worklist-lattice",
            "ryo_operators::operator_catalog::concepts::worklist_lattice::service::read_lattice"
        ),
        // The item spans the full kernel run, including early lattice failures.
        (WorklistReplay, Worklist, "worklist", "item.worklist","ryo_operators::operator_catalog::collections::operators::worklist::item::run"),
        (WorklistFieldsReplay, Worklist, "worklist", "kernel.worklist-columns","ryo_operators::operator_catalog::concepts::worklist_columns::service::bind_worklist"),
        (SubtreeClassReplay, SubtreeClass, "subtree-class"),
        (BaseReplay, Base, "base"),
        (RenderSyntaxReplay, RenderSyntax, "render-syntax"),
    );
    Ok(())
}

/// Check the decision to push keys into a partner.
pub(crate) struct Probe;
impl PartitionCase for Probe {
    const OPERATION: OperationId = OperationId::new("kernel.partition-probe");
    type Observer = ComponentKit;
    fn observer(kit: RecordingKit) -> ComponentKit {
        kit.at_point("ryo_operators::kernels::concepts::keyed::service::pair_probe_eligibility")
    }
    const GRAPH: PartitionGraph = PartitionGraph::Ordered;
}
/// Materialize the qualifying partner keys.
pub(crate) struct Restrict;
impl PartitionCase for Restrict {
    const OPERATION: OperationId = OperationId::new("kernel.restrict-partition");
    type Observer = ComponentKit;
    fn observer(kit: RecordingKit) -> ComponentKit {
        kit.at_point(
            "ryo_operators::kernels::concepts::partition_binding::service::restrict_source",
        )
    }
    const GRAPH: PartitionGraph = PartitionGraph::Ordered;
}
/// Unwind a restricted nested antijoin.
pub(crate) struct NestedAnti;
impl PartitionCase for NestedAnti {
    const OPERATION: OperationId = OperationId::new("kernel.restricted-anti");
    type Observer = ComponentKit;
    fn observer(kit: RecordingKit) -> ComponentKit {
        kit.at_point(
            "ryo_operators::kernels::concepts::restricted::service::finish_restricted_anti",
        )
    }
    const GRAPH: PartitionGraph = PartitionGraph::Nested;
}

/// Restore the original union before measuring its worker's packing loan.
pub(crate) fn restore_union<Words>(
    kit: impl Instruments,
    dictionaries: Words,
    data: Invocation,
) -> Result<
    (
        Work<impl TreeReadServicePort, Words, impl RunServicePort<Store>>,
        Oracle,
    ),
    OperatorFault,
>
where
    Words: InternServicePort,
{
    let sources = (0..data.shapes.len()).map(|ordinal| PlanInput::Supplied(ordinal.into()));
    let work = run_factory::restore(
        run_factory::empty_tree(),
        dictionaries,
        &data.call,
        sources,
        &data.shapes,
        data.tables,
        kit,
    )?;
    Ok((work, data.oracle))
}

/// Measure opening one restricted frame on a populated caller. The outer replay
/// also includes the isolated lookup and teardown, but not the original union.
pub(crate) struct RestrictedRunReplay;

impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for RestrictedRunReplay
{
    const OPERATION: OperationId = OperationId::new("run.restricted");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = (NodeTable<TestTable>, &'a Self::Prepared)
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, words, (tree, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let recorder = kit.at_point("operators.worker.restrict");
        let services = bind(recorder.clone(), &tree, words.clone());
        let mut case = fixtures::prepare(
            (tree, services),
            words,
            capture,
            recorder,
            false,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        // Prime a real caller slot. An empty caller cannot expose failed restoration.
        if !matches!(
            run_factory::execute(&mut case.prepared).map_err(fixtures::err)?,
            NodeTable::Materialized(_)
        ) {
            return Err(fixtures::err(
                "expected a populated caller before restriction",
            ));
        }
        Ok(case)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let isolated = state.worker.restricted_frame().table(state.node);
        (isolated, state)
    }

    fn verify<'a>(
        expected: &Self::Expected,
        (isolated, caller): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        checks.check(
            "isolated-frame",
            match isolated {
                NodeTable::Absent => Ok(()),
                NodeTable::Empty | NodeTable::Materialized(_) => Err(fixtures::err(
                    "the restricted frame exposed its caller's output",
                )),
            },
        );
        fixtures::verify(expected, Ok(caller.worker.table(caller.node)), checks);
    }
}
