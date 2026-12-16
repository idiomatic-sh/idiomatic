//! Construct a worker driver with its installed kernel and stop services.
use super::run_driver::{PartitionCase, WorkerCase};
use crate::builder::Work;
use crate::fixtures::{CapturedTable, Invocation, Oracle};
use crate::fixtures::{PartitionGraph, Services};
use crate::tables::{Store, TestTable, TestWriter};
use crate::{builder, fixtures};
use divan::Bencher;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use op::compare::types::{
    Comparator, ExpressionColumn, PlanExpression, RowComparison, SourceAlias,
};
use op::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use op::operator_catalog::interface::OperatorCatalogServicePort as _;
use op::operator_catalog::types::SelectArguments;
use rustc_hash::FxHashSet;
use ryo_operators as op;
use ryo_operators::file_run::{factory as file_run, interface::FileRunServicePort as _};
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::kernels::concepts::graph_index_binding::factory as indexes;
use ryo_operators::kernels::concepts::graph_index_binding::interface::{
    ComponentEdgesServicePort as _, GraphIndexBindingServicePort, GraphIndexServicePort as _,
    GraphPublishServicePort as _,
};
use ryo_operators::kernels::concepts::graph_read_binding::factory as readers;
use ryo_operators::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use ryo_operators::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort as _;
use ryo_operators::kernels::concepts::rows_kernel::interface::RowsKernelServicePort as _;
use ryo_operators::kernels::concepts::storage::schema::{DirectedEdge, GraphFault};
use ryo_operators::kernels::concepts::traversal_binding::types::OrderedLoan;
use ryo_operators::kernels::schema::{Destinations, Endpoints, GraphScratch};
use ryo_operators::operator_catalog::collections::operators::base::types::BaseWriter;
use ryo_operators::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use ryo_operators::operator_catalog::collections::operators::rows::types::RowsWriter;
use ryo_operators::operator_catalog::collections::operators::union::types::UnionWriter;
use ryo_operators::operator_catalog::concepts::ordered_dfs_kernel::{
    factory as ordered_dfs,
    interface::{OrderedDfsKernelServicePort, OrderedDfsKernelSessionServicePort as _},
};
use ryo_operators::operator_catalog::concepts::output_binding::{
    factory as output_binding,
    interface::{OutputBindingServicePort, RowsOutput},
};
use ryo_operators::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use ryo_operators::operator_catalog::types::OrderedDfsArguments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use ryo_operators::run::concepts::worker_output::types::WrittenTable;
use ryo_operators::run::concepts::writers::interface::WritersServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorName, prepare::types::PlanInput, prepare::types::TreeForm,
    prepare::types::TreeInput, run::types::NativeExtent, run::types::NodeTable,
    scalar_bindings::interface::ScalarBindingsServicePort as _,
};
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError, Suite,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount, TextId};
use ryo_table::answer_write::interface::AnswerWriteServicePort as AnswerWrite;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::{AnswerLocation, CellKind, PackedColumn, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Construct the complete file worker driver.
pub(crate) fn run_new(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = builder::kernels(ryo_symbols::factory::new(Off), Off);
    let stops = ryo_operators::stops::factory::new(
        ryo_operators::stops::concepts::decision::factory::new(
            builder::evaluation(kernels.selected_functions().clone(), &Off),
            ryo_operators::stops::concepts::sets::factory::new(Off),
            Off,
        ),
        builder::prefix(Off, &builder::empty_tree()),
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
                        ryo_operators::run::concepts::node_publication::factory::new(
                            Off,
                            ryo_operators::run::concepts::worker_recipe::factory::new(Off),
                        ),
                        ryo_operators::fact_selection::factory::new(Off),
                        Off,
                    ),
                    ryo_operators::frame_owner::factory::new(Store::<false>::default(), Off),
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
            file_run::new(&mut work.worker, &mut work.input, &mut work.context).as_of_excluding(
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
        builder::execute(state)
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
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Inputs read from the pre-instrumentation worker.
#[derive(serde::Deserialize)]
struct WorkerInput {
    /// Context-specific outcomes returned by the captured syntax renderer.
    #[serde(default)]
    rendered: BTreeMap<String, Vec<Option<String>>>,
    /// Full debug representation written by the original typed call.
    call: String,
    /// Contents of the original open source file.
    source: String,
    /// Symbol spellings in original intern order.
    symbols: Vec<String>,
    /// Original source tables in argument order.
    tables: Vec<CapturedTable>,
}
/// Full returned relation and dictionary from the original worker.
#[derive(serde::Deserialize, Eq, PartialEq)]
pub(crate) struct WorkerAnswer {
    /// All column names in order.
    names: Vec<String>,
    /// All physical column kinds in order.
    kinds: Vec<String>,
    /// Every row in the original order.
    rows: Vec<Vec<u64>>,
    /// Complete output dictionary binding word identities to file-independent spellings.
    symbols: BTreeMap<u32, String>,
}

/// Restore, run and observe one actual bound worker call using the selected recorder.
pub(crate) struct HistoricalWorkerReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(T::Observer, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: WorkerCase,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for HistoricalWorkerReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = Work<Tree, Words, D>;
    type Expected = WorkerAnswer;
    type Output<'a>
        = Result<(NodeTable<TestTable>, &'a Dictionary), OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let expected_calls = T::CALLS.get();
        if capture.operation_count(T::OPERATION)? != expected_calls {
            return Err(fixtures::err(
                "unexpected operation count for the captured worker invocation",
            ));
        }
        let input: WorkerInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected: WorkerAnswer =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        if expected.rows.is_empty()
            || expected.names.len() != expected.kinds.len()
            || expected
                .rows
                .iter()
                .any(|row| row.len() != expected.names.len())
        {
            return Err(fixtures::err(
                "historical worker answer must contain complete, nonempty rows",
            ));
        }
        let catalog = builder::operator_catalog(Off);
        let call = crate::test_operations::calls()
            .into_iter()
            .find(|call| catalog.name(call) == T::KIND)
            .ok_or_else(|| fixtures::err("missing original worker call"))?;
        // A base relation has no upstream query steps, but opens its provider table directly.
        let table_count = if T::KIND == OperatorName::Base {
            1
        } else {
            catalog.inputs(&call).0.len()
        };
        if format!("{call:?}") != input.call || input.tables.len() != table_count {
            return Err(fixtures::err(
                "typed call or its input count differs from the original capture",
            ));
        }
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        for (id, word) in input.symbols.iter().enumerate() {
            if u32::from(dictionaries.intern(&mut dictionary, word.as_bytes().into()))
                != u32::try_from(id).map_err(fixtures::err)?
            {
                return Err(fixtures::err(
                    "captured dictionaries must preserve word identity",
                ));
            }
        }
        let mut shapes = Vec::new();
        let mut tables = Vec::new();
        for table in input.tables {
            let (shape, data) =
                fixtures::source(&table.columns, &table.names, &table.kinds, table.rows)?;
            shapes.push(shape);
            tables.push(data);
        }
        if let OperatorCall::Worklist(arguments) = &call {
            let output = catalog
                .shape(&call, &shapes.iter().collect::<Vec<_>>())
                .map_err(fixtures::err)?;
            super::run_driver::check_worklist(
                &builder::worklist(Off),
                &builder::paired_columns(Off),
                arguments,
                &shapes,
                &tables,
                &output,
                &expected.rows,
            )?;
        }
        let count = u32::try_from(tables.len()).map_err(fixtures::err)?;
        let sources = (0..count)
            .map(|id| PlanInput::Relation(id.into()))
            .collect::<Vec<_>>();
        let observer = T::observer(kit);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        let projection = T::SEED_CLOSURE.then(seed_projection);
        let root = (&call, sources.as_slice());
        let join_sources = [PlanInput::Relation(0.into()), PlanInput::Node(0.into())];
        let steps: &[_] = if let Some(select) = &projection {
            &[root, (select, join_sources.as_slice())]
        } else {
            &[root]
        };
        let mut prepared = fixtures::restore_dictionary(
            file_tree,
            dictionaries.clone(),
            steps,
            &shapes,
            tables,
            observer,
            dictionary,
        )
        .map_err(fixtures::err)?;
        prepared.context.bytes = input.source.into_bytes();
        prepared.context.rendered = input.rendered;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state).map(|table| (table, &state.context.dictionary))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-table-and-dictionary",
            actual
                .map_err(fixtures::err)
                .and_then(|(table, dictionary)| {
                    let NodeTable::Materialized(table) = table else {
                        return Err(fixtures::err("expected a materialized worker output"));
                    };
                    if !table.names().eq(expected.names.iter().map(String::as_str))
                        || table.rows_as_words() != expected.rows
                    {
                        return Err(fixtures::err(
                            "column names or returned row words differ from the historical answer",
                        ));
                    }
                    let reader = table.reader();
                    for (ordinal, kind) in expected.kinds.iter().enumerate() {
                        let index = u32::try_from(ordinal).map_err(fixtures::err)?;
                        if format!("{:?}", reader.kind(index.into())) != *kind {
                            return Err(fixtures::err("returned column kinds differ"));
                        }
                    }
                    let count = u64::from(TextCount::from(dictionary));
                    if count != u64::try_from(expected.symbols.len()).map_err(fixtures::err)?
                        || expected.symbols.iter().any(|(&index, spelling)| {
                            u64::from(index) >= count
                                || <&[u8]>::from(TextBytes::from(&dictionary[index.into()]))
                                    != spelling.as_bytes()
                        })
                    {
                        return Err(fixtures::err(
                            "decoded output dictionary differs from the historical answer",
                        ));
                    }
                    Ok(())
                }),
        );
    }
}

/// The captured edge table has exactly one row per parent in traversal order.
/// Drive from those same rows so the frozen full closure remains the exact oracle.
fn seed_projection() -> OperatorCall {
    let alias = |text: &str| SourceAlias::Written(text.to_owned().into());
    let column = |source, field: &str| {
        PlanExpression::Column(ExpressionColumn {
            alias: alias(source),
            column: field.to_owned().into(),
        })
    };
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                alias: alias("driver"),
                step: 0.into(),
            },
            SelectSource {
                alias: alias("reach"),
                step: 1.into(),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                SelectItem {
                    name: "parent".to_owned().into(),
                    value: column("driver", "parent"),
                },
                SelectItem {
                    name: "child".to_owned().into(),
                    value: column("reach", "child"),
                },
            ]
            .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::Equal,
                left: Box::new(column("driver", "parent")),
                right: Box::new(column("reach", "parent")),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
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
        ),|kit|crate::fixtures::bind_scan(crate::builder::empty_tree(), crate::fixtures::bind_words(kit), crate::fixtures::services))?;
    };
}

/// Register each selectable native operation with its own checked historical capture.
pub(crate) fn historical_worker_replays(
    suite: &mut Suite,
    directory: &Path,
) -> Result<(), ReplayError> {
    direct_ordered_dfs(suite, directory)?;
    direct_rows(suite, directory)?;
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

/// Both operations use the archived single edge table.
#[derive(serde::Deserialize)]
struct EdgeInput {
    /// Exactly one table from the registered operator.
    tables: [CapturedTable; 1],
}

/// The complete ordered closure recorded by the historical worker.
#[derive(serde::Deserialize)]
struct ClosureAnswer {
    /// Original parent and child values in discovery order.
    rows: Vec<[u64; 2]>,
}

/// The selected service and immutable physical source restored per sample.
struct Graph<G> {
    /// Worker with the selected component recorder.
    worker: G,
    /// Original physical input columns.
    source: TestTable,
    /// Layout used to resolve both endpoint names.
    shape: Shape,
    /// Physical output layout prepared outside the timed graph traversal.
    output: Shape,
}

/// One verified stream of ordered edge pairs.
enum GraphStream {
    /// Cycle detection consumes each input edge in source order.
    Input(Vec<DirectedEdge>),
    /// The writer receives distinct reachable pairs in discovery order.
    Closure(TestTable),
}

/// Replay the physical read for cycles or full publication for closure.
/// Closure wall time includes indexing and writer setup. The component clock
/// measures only the selected publication span.
struct GraphReplay<const CYCLES: bool>;
impl<G: GraphIndexBindingServicePort + 'static, const CYCLES: bool> ReplayCase<RecordingKit, G>
    for GraphReplay<CYCLES>
{
    const OPERATION: OperationId = if CYCLES {
        OperationId::new("kernel.cycle-read")
    } else {
        OperationId::new("kernel.graph-publish")
    };
    type Prepared = Graph<G>;
    type Expected = Vec<[u64; 2]>;
    type Output<'a>
        = Result<GraphStream, GraphFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: G,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let EdgeInput { tables: [input] } =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let (shape, source) = input.to_table()?;
        let expected = if CYCLES {
            // Read the independently captured columns without opening a production cursor.
            let column = |name: &str| {
                input
                    .names
                    .iter()
                    .position(|field| field == name)
                    .and_then(|position| input.columns.get(position))
                    .ok_or_else(|| fixtures::err("captured endpoint is missing"))
            };
            column("parent")?
                .iter()
                .zip(column("child")?)
                .map(|(&parent, &child)| [parent, child])
                .collect()
        } else {
            let answer: ClosureAnswer =
                serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
            answer.rows
        };
        if expected.is_empty() {
            return Err(fixtures::err("graph capture must contain edges"));
        }
        let output = Shape::from(
            ["parent", "child"]
                .map(|name| ShapeColumn {
                    name: name.to_owned().into(),
                    kind: CellKind::Node,
                })
                .to_vec(),
        );
        Ok(Preparation {
            prepared: Graph {
                output,
                worker: kit,
                source,
                shape,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reader = state.source.reader();
        let endpoints = Endpoints {
            start: &"parent".to_owned().into(),
            end: &"child".to_owned().into(),
        };
        if CYCLES {
            let edges = G::Edges::from((&state.worker, &reader))
                .component_edges(endpoints, &state.shape)?;
            return Ok(GraphStream::Input(edges.collect()));
        }
        let mut scratch = GraphScratch::default();
        let columns = G::Index::from((&state.worker, &reader, &mut scratch)).index_graph(
            endpoints,
            &[],
            &state.shape,
            Destinations::Reachable,
        )?;
        let mut writer = TestWriter::new(&state.output);
        G::Publish::from((&state.worker, &columns, &mut scratch, &mut writer))
            .write_graph(Destinations::Reachable)?;
        Ok(GraphStream::Closure(TableWrite::finish(writer)))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = match actual {
            Ok(GraphStream::Input(edges)) => {
                edges
                    .into_iter()
                    .eq(expected.iter().map(|&[parent, child]| {
                        DirectedEdge::from((CellWord::from(parent), CellWord::from(child)))
                    }))
            }
            Ok(GraphStream::Closure(table)) => table.rows_as_words() == *expected,
            Err(fault) => {
                checks.check(
                    "ordered-graph-pairs",
                    Err(fixtures::err(format!("{fault:?}"))),
                );
                return;
            }
        };
        checks.check(
            "ordered-graph-pairs",
            if correct {
                Ok(())
            } else {
                Err(fixtures::err(
                    "graph output differs from the captured pairs",
                ))
            },
        );
    }
}

/// Observe only the selected write under each symbol order.
fn direct_rows(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    let literals = Capture::manifest(&directory.join("rows"));
    let literal_outputs = |kit: RecordingKit| {
        output_binding::new(
            kit.at_point(
                "ryo_operators::operator_catalog::collections::operators::rows::item::run",
            ),
            BaseWriter::default(),
            RowsWriter::default(),
            UnionWriter::default(),
        )
    };
    suite.run_with::<DirectRowsReplay<false>, _>(&literals, literal_outputs)?;
    suite.run_with::<DirectRowsReplay<true>, _>(&literals, literal_outputs)
}

/// The selected output worker and one table of bound literal words.
struct LiteralBatch<P> {
    /// Worker retained across the complete write.
    worker: P,
    /// Physical symbol columns from the typed call.
    shape: Shape,
    /// Bound independently of the historical output.
    rows: Vec<Box<[TextId]>>,
}

/// Reordering the dictionary preserves the text but changes the required output words.
struct DirectRowsReplay<const REVERSE: bool>;
impl<P: OutputBindingServicePort + 'static, const REVERSE: bool> ReplayCase<RecordingKit, P>
    for DirectRowsReplay<REVERSE>
{
    const OPERATION: OperationId = if REVERSE {
        OperationId::new("kernel.write-rows-reversed")
    } else {
        OperationId::new("kernel.write-rows")
    };
    type Prepared = LiteralBatch<P>;
    type Expected = Vec<Vec<u64>>;
    type Output<'a>
        = TestTable
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: P,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<RecordingKit, P>>::OPERATION)? != 1 {
            return Err(fixtures::err("expected one literal table write"));
        }
        let mut input: WorkerInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let answer: WorkerAnswer =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        let call = crate::test_operations::calls()
            .into_iter()
            .find(|call| matches!(call, OperatorCall::Rows(_)))
            .ok_or_else(|| fixtures::err("missing literal call"))?;
        if format!("{call:?}") != input.call || !input.tables.is_empty() {
            return Err(fixtures::err("literal input differs from capture"));
        }
        let shape = builder::operator_catalog(Off)
            .shape(&call, &[])
            .map_err(fixtures::err)?;
        let OperatorCall::Rows(literals) = call else {
            return Err(fixtures::err("expected a literal table"));
        };
        let literals = literals.as_ref();
        if answer.rows.is_empty()
            || answer.rows.len() != literals.rows.len()
            || answer.names.is_empty()
            || answer.names.len() != answer.kinds.len()
            || !literals
                .columns
                .iter()
                .map(AsRef::as_ref)
                .eq(answer.names.iter().map(String::as_str))
            || answer.kinds.iter().any(|kind| kind != "Symbol")
            || answer
                .rows
                .iter()
                .any(|row| row.len() != answer.names.len())
            || answer.symbols.len() != input.symbols.len()
            || !input.symbols.iter().enumerate().all(|(index, symbol)| {
                u32::try_from(index)
                    .ok()
                    .and_then(|id| answer.symbols.get(&id))
                    == Some(symbol)
            })
        {
            return Err(fixtures::err("invalid literal table or dictionary"));
        }
        let mut expected = answer.rows;
        if REVERSE {
            input.symbols.reverse();
            // The frozen answer uses ordinal IDs. Derive the new expected IDs by
            // reflection, independently of the live interner and writer.
            let count = u64::try_from(input.symbols.len()).map_err(fixtures::err)?;
            let mut changed = false;
            for id in expected.iter_mut().flatten() {
                if *id >= count {
                    return Err(fixtures::err("unknown literal ID"));
                }
                let reversed = count - 1 - *id;
                changed |= *id != reversed;
                *id = reversed;
            }
            if !changed {
                return Err(fixtures::err("reversal must distinguish the literal IDs"));
            }
        }
        let words = ryo_symbols::factory::new(Off);
        let mut dictionary = words.layer(&FrozenDictionary::default());
        for (ordinal, symbol) in input.symbols.iter().enumerate() {
            let id = words.intern(&mut dictionary, symbol.as_bytes().into());
            if usize::try_from(u32::from(id)) != Ok(ordinal) {
                return Err(fixtures::err(
                    "literal dictionary IDs must follow insertion order",
                ));
            }
        }
        let rows = literals
            .rows
            .iter()
            .map(|row| {
                row.cells
                    .iter()
                    .map(|text| words.intern(&mut dictionary, text.as_ref().as_bytes().into()))
                    .collect()
            })
            .collect();
        Ok(Preparation {
            prepared: LiteralBatch {
                worker: kit,
                shape,
                rows,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let mut out = TestWriter::new(&state.shape);
        <P::Rows as RowsOutput<_>>::Writer::from((state.worker.output_policy(), &mut out))
            .write_rows(&state.rows);
        TableWrite::finish(out)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "literal-words",
            if actual.rows_as_words() == *expected {
                Ok(())
            } else {
                Err(fixtures::err("literal words differ from captured ordinals"))
            },
        );
    }
}

/// Restore the two inputs and keep one traversal workspace for the measured call.
struct DfsInputs<P, D> {
    /// Traversal selected independently of column access.
    traversal: D,
    /// Worker selected at registration.
    pair: P,
    /// Root and edge tables in argument order.
    inputs: [(Shape, TestTable); 2],
    /// Captured column choices.
    arguments: OrderedDfsArguments,
    /// Output layout derived from the typed call.
    output: Shape,
    /// Storage borrowed by the kernel.
    walk: Walk,
}

/// Change one visit number without changing the schema or the number of rows.
#[derive(PartialEq)]
struct Visits(WorkerAnswer);
impl Counterexample<DirectDfsReplay> for Visits {
    fn change(&mut self) -> Result<(), ReplayError> {
        let first = self
            .0
            .rows
            .first_mut()
            .and_then(|row| row.last_mut())
            .ok_or_else(|| fixtures::err("missing captured visit number"))?;
        *first ^= 1;
        Ok(())
    }
}

/// Measure only the traversal entered through the open pair.
struct DirectDfsReplay;
impl<P: PairedBindingServicePort + 'static, D: OrderedDfsKernelServicePort + 'static>
    ReplayCase<RecordingKit, (P, D)> for DirectDfsReplay
{
    const OPERATION: OperationId = OperationId::new("kernel.direct-ordered-dfs");
    type Prepared = DfsInputs<P, D>;
    type Expected = Visits;
    type Output<'a>
        = Result<TestTable, OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (pair, traversal): (P, D),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<RecordingKit, (P, D)>>::OPERATION)? != 1 {
            return Err(fixtures::err("expected a single direct DFS invocation"));
        }
        let input: WorkerInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let answer: WorkerAnswer =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        if answer.rows.is_empty()
            || answer.names.is_empty()
            || answer.kinds.len() != answer.names.len()
            || answer
                .rows
                .iter()
                .any(|row| row.len() != answer.names.len())
        {
            return Err(fixtures::err("expected complete nonempty DFS visits"));
        }
        let [roots, edges] = input.tables.as_slice() else {
            return Err(fixtures::err("expected DFS roots and edges"));
        };
        let inputs = [roots.to_table()?, edges.to_table()?];
        let call = crate::test_operations::calls()
            .into_iter()
            .find(|call| matches!(call, OperatorCall::OrderedDfs(_)))
            .ok_or_else(|| fixtures::err("captured DFS call changed"))?;
        if format!("{call:?}") != input.call {
            return Err(fixtures::err("DFS arguments differ from capture"));
        }
        let output = builder::operator_catalog(Off)
            .shape(&call, &[&inputs[0].0, &inputs[1].0])
            .map_err(fixtures::err)?;
        let OperatorCall::OrderedDfs(arguments) = call else {
            return Err(fixtures::err("expected ordered DFS"));
        };
        // This kernel emits the numeric visit ordinal last and does not intern words.
        // Reject captures that would need a different oracle before touching the worker.
        if answer.names.last().map(String::as_str) != Some(arguments.output.as_ref())
            || answer.kinds.last().map(String::as_str) != Some("Number")
            || !answer
                .symbols
                .iter()
                .enumerate()
                .all(|(index, (key, text))| {
                    usize::try_from(*key) == Ok(index) && input.symbols.get(index) == Some(text)
                })
            || answer.symbols.len() != input.symbols.len()
        {
            return Err(fixtures::err(
                "invalid DFS visit column or changed dictionary",
            ));
        }
        Ok(Preparation {
            prepared: DfsInputs {
                pair,
                traversal,
                inputs,
                arguments,
                output,
                walk: Walk::default(),
            },
            expected: Visits(answer),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let [(root_shape, roots), (edge_shape, edges)] = &state.inputs;
        let mut writer = TestWriter::new(&state.output);
        {
            let left = roots.reader();
            let right = edges.reader();
            let pair = P::Pair::from((state.pair.pair_policy(), &left, &right, [], &mut writer));
            D::Session::from((&state.traversal, OrderedLoan::from((pair, &mut state.walk))))
                .write_ordered_dfs(&state.arguments, root_shape, edge_shape)?;
        }
        Ok(TableWrite::finish(writer))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-visits",
            actual.map_err(fixtures::err).and_then(|table| {
                let answer = &expected.0;
                if !table.names().eq(answer.names.iter().map(String::as_str))
                    || !table
                        .shape()
                        .as_ref()
                        .iter()
                        .map(|column| format!("{:?}", column.kind))
                        .eq(answer.kinds.iter().cloned())
                    || table.rows_as_words() != answer.rows
                {
                    return Err(fixtures::err(
                        "ordered DFS schema or visit rows differ from capture",
                    ));
                }
                Ok(())
            }),
        );
    }
}

/// Restore a fresh pair and observe one kernel call per sample.
fn direct_ordered_dfs(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    const POINT: &str =
        "ryo_operators::operator_catalog::concepts::ordered_dfs_kernel::service::write_ordered_dfs";
    suite.run_with::<DirectDfsReplay, _>(
        &Capture::manifest(&directory.join("ordered-dfs")),
        |kit| {
            (
                builder::paired_columns(Off),
                ordered_dfs::new(kit.at_point(POINT)),
            )
        },
    )
}

/// Measure the physical edge stream and publication separately from worker dispatch.
fn graph_loan_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    suite.run_with::<GraphReplay<true>, _>(
        &Capture::manifest(&directory.join("cycles")),
        |kit| {
            let scope =
                kit.at_point("ryo_operators::kernels::concepts::graph_read_binding::service::read");
            indexes::new(scope.clone(), readers::new(scope))
        },
    )?;
    suite.run_with::<GraphReplay<false>, _>(&Capture::manifest(&directory.join("closure")), |kit| {
        let scope = kit.at_point(
            "ryo_operators::kernels::concepts::graph_index_binding::service::write_graph",
        );
        indexes::new(scope.clone(), readers::new(scope))
    })
}

/// Replay graph traversal and syntax tree operations on their captured inputs.
fn graph_worker_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    graph_loan_replays(suite, directory)?;
    suite.run_with::<HistoricalWorkerReplay<WorklistFrontierReplay>, _>(
        &Capture::manifest(&directory.join("worklist")),
        |kit| {
            fixtures::bind_scan(
                builder::empty_tree(),
                fixtures::bind_words(kit),
                fixtures::services,
            )
        },
    )?;
    suite.run_with::<HistoricalWorkerReplay<SeededProjectionReplay>, _>(
        &Capture::manifest(&directory.join("closure")),
        |kit| {
            fixtures::bind_scan(
                builder::empty_tree(),
                fixtures::bind_words(kit),
                fixtures::services,
            )
        },
    )?;
    suite.run_with::<HistoricalWorkerReplay<SeededResetReplay>, _>(
        &Capture::manifest(&directory.join("closure")),
        |kit| {
            fixtures::bind_scan(
                builder::empty_tree(),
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

/// Original source and two element boundaries from the file-worker case.
#[derive(serde::Deserialize)]
struct FileInput {
    /// Source containing CRLF, a multibyte character and CR.
    source: String,
    /// Start byte of the token.
    start: u32,
    /// Exclusive end of the token.
    end: u32,
    /// Decoded token payload.
    decoded: String,
    /// Exclusive end of the root.
    root_end: u32,
    /// Distinct fallback values that expose accidental provider reads.
    supplied: [u64; 9],
}

/// Measure native projection independently of graph preparation and base execution.
pub(crate) struct PlacesReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for PlacesReplay
{
    const OPERATION: OperationId = OperationId::new("run.native-places");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (mut storage, bind)) = kit;
        if capture.operation_count(
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )? != 1
        {
            return Err(fixtures::err("expected one native projection"));
        }
        let file: FileInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let shape = Shape::from(
            (0..file.supplied.len())
                .map(|number| ShapeColumn {
                    name: format!("column{number}").into(),
                    kind: CellKind::Number,
                })
                .collect::<Vec<_>>(),
        );
        let fallback = TestTable::from_rows(&shape, &[&file.supplied]);
        let tree = TreeInput {
            relation: 0.into(),
            catalog: Relation::SyntaxTree,
            slot: 0.into(),
            form: TreeForm::Places,
            columns: &[],
        };
        {
            let writer = storage.writer(2.into());
            writer.enter_node(0.into(), 0.into(), 0.into());
            writer.decoded_token(
                1.into(),
                1.into(),
                file.start.into(),
                file.end.into(),
                file.decoded.as_str().into(),
            );
            writer.leave_node(file.root_end.into());
            let _root = writer.finished();
        }
        let observer =
            kit.at_point("ryo_operators::run::concepts::native_tables::service::materialize");
        let services = bind(observer.clone(), &storage, dictionaries.clone());
        let file_tree = (storage, services);
        let mut prepared = fixtures::restore_graph_bound(
            file_tree,
            dictionaries.clone(),
            &[(&OperatorCall::Base(0.into()), &[PlanInput::Tree(tree)])],
            &[shape],
            vec![fallback],
            observer,
        )
        .map_err(fixtures::err)?;
        prepared.context.bytes = file.source.into_bytes();
        prepared.input.extent = NativeExtent::Whole;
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
impl<Owner: ?Sized> Counterexample<Owner> for WorkerAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        if let Some(cell) = self.rows.first_mut().and_then(|row| row.last_mut()) {
            <u64 as Counterexample<Owner>>::change(cell)?;
        } else {
            <Vec<String> as Counterexample<Owner>>::change(&mut self.names)?;
        }
        Ok(())
    }
}

/// This workflow point times only the pack call. The benchmark owns the clock.
const PACK: &str = "operators.worker.loan.pack";

/// One restored union output, ready for transport.
pub(crate) struct Transfer<D> {
    /// Worker from the original union.
    worker: D,
    /// Physical layout prepared before the clock.
    layout: Shape,
    /// Validated input to the measured call.
    source: TestTable,
    /// Selected by the benchmark root.
    kit: RecordingKit,
    /// Actual work in the source, independent of the archived answer.
    input: MeasurementCount,
}

/// Preserve the captured dimensions and challenge one physical cell in audit mode.
#[derive(PartialEq, Eq)]
pub(crate) struct PackedAnswer(pub(super) Oracle);

impl<Owner: ?Sized> Counterexample<Owner> for PackedAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        let word = self
            .0
            .columns
            .iter_mut()
            .flatten()
            .next()
            .ok_or_else(|| fixtures::err("missing union cells"))?;
        <u64 as Counterexample<Owner>>::change(word)
    }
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
    let work = builder::restore(
        builder::empty_tree(),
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
            builder::execute(&mut case.prepared).map_err(fixtures::err)?,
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

/// Derived identity transport of each corpus's recorded union. This measures
/// the loan with the local collaborator. Adapter costs are measured separately
/// in the store crate's production packing benchmarks.
pub(crate) struct WorkerWriteReplay;

impl<
    Words: InternServicePort,
    Tree: TreeReadServicePort,
    D: RunServicePort<Store> + 'static,
    Bind: FnOnce(
        RecordingKit,
        Words,
        Invocation,
    ) -> Result<(Work<Tree, Words, D>, Oracle), OperatorFault>,
> ReplayCase<RecordingKit, (RecordingKit, Words, Bind)> for WorkerWriteReplay
{
    const OPERATION: OperationId = OperationId::new("worker.pack");
    type Prepared = Transfer<D>;
    type Expected = PackedAnswer;
    type Output<'a> = (&'a mut Transfer<D>, Result<TestTable, TableError>);

    fn prepare(
        capture: &Capture,
        (kit, dictionaries, bind): (RecordingKit, Words, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, false, OperationId::new("union"))?;
        let (mut prepared, expected) =
            bind(kit.clone(), dictionaries, data).map_err(fixtures::err)?;
        let NodeTable::Materialized(output) =
            builder::execute(&mut prepared).map_err(fixtures::err)?
        else {
            return Err(fixtures::err("recorded union produced no table"));
        };
        let mut worker = prepared.worker;
        worker.ended();
        let shape = Shape::from(
            output
                .names()
                .zip(0_u32..)
                .map(|(name, ordinal)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind: output.kind(ordinal.into()),
                })
                .collect::<Vec<_>>(),
        );
        let layout = worker.writes().prepare(&shape);
        let mut fill = worker.writes().write_filled(&layout);
        let columns =
            Vec::try_from(output).map_err(|_shared| fixtures::err("union still shared"))?;
        for column in columns {
            TableFill::column(&mut fill, column);
        }
        let validated = fill.filled().map_err(fixtures::err)?;
        let source = worker.as_ref().bound(&validated);
        if worker.writes().columns(&source).width() != shape.as_ref().len().into() {
            return Err(fixtures::err(
                "restored worker width differs from the union schema",
            ));
        }
        let input = MeasurementCount {
            name: "rows_in".into(),
            value: u64::try_from(usize::from(source.rows()))
                .map_err(fixtures::err)?
                .into(),
        };
        Ok(Preparation {
            prepared: Transfer {
                worker,
                layout,
                source,
                kit,
                input,
            },
            expected: PackedAnswer(expected),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let packed =
            state
                .kit
                .measure_with_counts(PACK.into(), std::slice::from_ref(&state.input), || {
                    state.worker.writes().pack(
                        &state.source,
                        0.into(),
                        state.layout.as_ref().iter().map(|_| PackedColumn::Original),
                    )
                });
        (state, packed)
    }
    fn verify<'a>(
        expected: &Self::Expected,
        (state, packed): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        let expected = &expected.0;
        let joined = packed.and_then(|piece| {
            let matches = usize::from(piece.width()) == expected.columns.len()
                && usize::from(piece.rows()) == expected.rows
                && (0_u32..).zip(&expected.columns).all(|(column, words)| {
                    words.len() == expected.rows
                        && (0_u32..).zip(words).all(|(row, word)| {
                            u64::from(piece.cell(row.into(), column.into())) == *word
                        })
                });
            checks.check(
                "packed-column-words",
                matches
                    .then_some(())
                    .ok_or_else(|| fixtures::err("packed columns differ from the recorded union")),
            );
            let result = state.worker.writes().population(&state.layout, &[&piece]);
            state.worker.writes().release(piece);
            result
        });
        match joined {
            Ok(table) => {
                fixtures::verify(expected, Ok(NodeTable::Materialized(table.clone())), checks);
                state.worker.writes().release(table);
            }
            Err(fault) => checks.check("ordered-cell-words", Err(fixtures::err(fault))),
        }
    }
}

/// Synthetic answer writing has no captured source positions. Cross-check the
/// answer writer with a separately populated plain row writer before timing.
pub(crate) fn worker_write_answers(bencher: Bencher<'_, '_>, size: u32) {
    let mut worker =
        fixtures::services(Off, &builder::empty_tree(), ryo_symbols::factory::new(Off)).worker;
    let shape = Shape::from(
        ["rule", "line", "column"]
            .map(|name| ShapeColumn {
                name: String::from(name).into(),
                kind: CellKind::Number,
            })
            .to_vec(),
    );
    let layout = worker.writes().prepare(&shape);
    let room = fixtures::checked(usize::try_from(size), "synthetic answer count").into();
    let mut plain = worker.writes().write(&layout, room);
    for ordinal in 0..size {
        TableWrite::row(
            &mut plain,
            &[
                u64::from(ordinal).into(),
                (u64::from(ordinal) + 1).into(),
                u64::from(size - ordinal).into(),
            ],
        );
    }
    let expected = TableWrite::finish(plain);
    let mut write = || {
        let mut answers = worker.writes().write_answers(&layout, room);
        for ordinal in 0..size {
            answers.answer(
                vec![u64::from(ordinal).into()].into_boxed_slice(),
                AnswerLocation {
                    line: (ordinal + 1).into(),
                    column: (size - ordinal).into(),
                },
            );
        }
        AnswerWrite::finish(answers)
    };
    assert_eq!(
        write().rows_as_words(),
        expected.rows_as_words(),
        "answer words and positions must agree with independent rows"
    );
    bencher.bench_local(write);
}

/// Publish the archived union through the two supported output protocols.
pub(crate) struct OutputReplay;

/// A fresh store per sample. The first table yields its owned columns, and verification
/// consumes the second table. No reusable table handles survive the sample.
pub(crate) struct Publication<W> {
    /// Policy selected by the benchmark root.
    policy: W,
    /// Store used by both writers.
    store: Store,
    /// Original input to publication.
    source: TestTable,
    /// Prepared physical schema.
    layout: Shape,
    /// Workload measurement.
    kit: RecordingKit,
    /// Size of the restored input.
    input: MeasurementCount,
}

impl<
    Words: InternServicePort,
    Tree: TreeReadServicePort,
    D: RunServicePort<Store> + 'static,
    Bind: FnOnce(
        RecordingKit,
        Words,
        Invocation,
    ) -> Result<(Work<Tree, Words, D>, Oracle), OperatorFault>,
    W: WritersServicePort + 'static,
> ReplayCase<RecordingKit, ((RecordingKit, Words, Bind), W)> for OutputReplay
{
    const OPERATION: OperationId = OperationId::new("run.output");
    type Prepared = Publication<W>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        ((kit, dictionaries, bind), policy): ((RecordingKit, Words, Bind), W),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, false, OperationId::new("run.output"))?;
        let (mut work, expected) = bind(kit.clone(), dictionaries, data).map_err(fixtures::err)?;
        let NodeTable::Materialized(source) = builder::execute(&mut work).map_err(fixtures::err)?
        else {
            return Err(fixtures::err("union produced no input for publication"));
        };
        let shape = Shape::from(
            source
                .names()
                .zip(0_u32..)
                .map(|(name, ordinal)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind: source.kind(ordinal.into()),
                })
                .collect::<Vec<_>>(),
        );
        let mut store = Store::default();
        let layout = store.prepare(&shape);
        let input = MeasurementCount {
            name: "rows_in".into(),
            value: u64::try_from(usize::from(source.rows()))
                .map_err(fixtures::err)?
                .into(),
        };
        Ok(Preparation {
            prepared: Publication {
                policy,
                store,
                source,
                layout,
                kit,
                input,
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.kit.measure_with_counts(
            "operators.run.output".into(),
            std::slice::from_ref(&state.input),
            || {
                let room = state.source.rows();
                let mut rows =
                    W::Writer::from((&state.policy, &mut state.store, &state.layout, room));
                {
                    let source = &state.source.reader();
                    let count = source.rows();
                    let batches = (0..usize::from(source.width())).map(|index| {
                        let cursor = source.column(u32::try_from(index).unwrap_or(u32::MAX).into());
                        (0..=u32::MAX)
                            .take(usize::from(count))
                            .map(move |row| cursor.at(row.into()))
                    });
                    rows.append(batches, count);
                }
                let written = rows.finish_lazy(Ok(()))?;
                let mut batch =
                    W::Writer::from((&state.policy, &mut state.store, &state.layout, room));
                match written {
                    WrittenTable::Empty if usize::from(room) == 0 => {}
                    WrittenTable::Empty => return Err(OperatorFault::NotRun),
                    WrittenTable::Materialized(table) => {
                        let columns =
                            Vec::try_from(table).map_err(|_shared| OperatorFault::WrongBinding)?;
                        let projection = batch.projection();
                        for column in columns {
                            projection.column(column);
                        }
                    }
                }
                batch.finish_lazy_table(Ok(())).map(NodeTable::Materialized)
            },
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}
