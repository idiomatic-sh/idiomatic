//! Construct a worker driver with its installed kernel and stop services.
use crate::builder::{Context, Inputs, Work};
use crate::fixtures::{CapturedTable, Invocation, Oracle};
use crate::fixtures::{PartitionGraph, Services};
use crate::tables::{Store, TestTable};
use crate::{builder, fixtures};
use divan::Bencher;
use instrumentation::{Instruments, MeasurementCount, Off};
use op::operator_catalog::interface::OperatorCatalogServicePort as _;
use ryo_operators as op;
use ryo_operators::compare::types::{Membership, Scalar};
use ryo_operators::file_run::{factory as file_run, interface::FileRunServicePort as _};
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::run::concepts::native_rows::interface::NativeRowsServicePort as _;
use ryo_operators::run::concepts::native_tables::interface::NativeTablesServicePort;
use ryo_operators::run::concepts::native_tables::schema::{
    BucketBudget, BucketMaterialize, BucketScan, NativeProjection,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{FileBuffers, WriterSlot};
use ryo_operators::run::types::{FrameColoring, FrameSlot, SlotColoring};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::{
    compare::types::ExpressionPair, compare::types::FunctionItems, compare::types::PlanConstant,
    compare::types::PlanExpression, compare::types::SourceAlias, operands::types::CountMark,
    operands::types::ProbeMark, operands::types::RowCondition, operands::types::SelectedColumns,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::OperatorItems, operator_catalog::types::OperatorName,
    operator_catalog::types::SelectArguments, prepare::types::PlanInput, prepare::types::TreeForm,
    prepare::types::TreeInput, run::types::NativeExtent, run::types::NodeTable,
};
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError, Suite,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextCount};
use ryo_table::answer_write::interface::AnswerWriteServicePort as AnswerWrite;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{AnswerLocation, CellKind, PackedColumn, ShapeColumn};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::Arc;

/// Construct the complete file worker driver.
pub(crate) fn run_new(bencher: Bencher<'_, '_>, size: u32) {
    let kernels = builder::kernels(ryo_symbols::factory::new(Off), Off);
    let stops = ryo_operators::stops::factory::new(
        builder::evaluation(FunctionItems, &Off),
        builder::prefix(Off, &builder::empty_tree()),
        Off,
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
                        ryo_operators::run::concepts::evaluate::factory::new(Off),
                        Off,
                    ),
                    Store::<false>::default(),
                    Off,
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

/// Choose exactly one source of attribution for a historical execution.
pub(crate) enum WorkerEntry {
    /// Measure the top-level catalog item.
    Item,
    /// Observe one named service call.
    Point(&'static str),
    /// Count consecutive calls to a named leaf inside the worker.
    Batch(&'static str, NonZeroU64),
}

/// Typed selection of one kernel call preserved by the historical worker capture.
pub(crate) trait WorkerCase {
    /// Operation selected by the replay CLI.
    const OPERATION: OperationId;
    /// Real registered operator whose arguments must match the historical invocation.
    const KIND: OperatorName;
    /// The measured entry and its call cardinality.
    const ENTRY: WorkerEntry = WorkerEntry::Item;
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

/// Restore, run and observe one actual bound worker call using the component recorder.
pub(crate) struct HistoricalWorkerReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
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
        let expected_calls = match T::ENTRY {
            WorkerEntry::Batch(_, calls) => calls.get(),
            WorkerEntry::Item | WorkerEntry::Point(_) => 1,
        };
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
        let catalog = op::operator_catalog::factory::new(OperatorItems, Off);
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
        let count = u32::try_from(tables.len()).map_err(fixtures::err)?;
        let sources = (0..count)
            .map(|id| PlanInput::Relation(id.into()))
            .collect::<Vec<_>>();
        let observer = match T::ENTRY {
            WorkerEntry::Batch(point, _) => kit.at_batch_point(point),
            WorkerEntry::Point(point) => kit.at_point(point),
            WorkerEntry::Item => kit.component(),
        };
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        let mut prepared = fixtures::restore_dictionary(
            file_tree,
            dictionaries.clone(),
            &[(&call, &sources)],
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

/// Register worker invocations and their optional nested service spans.
macro_rules! worker_case {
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
            $(const ENTRY: WorkerEntry = WorkerEntry::Point($point);)?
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
            "ryo_operators::kernels::service::kernel"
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
            "ryo_operators::operator_catalog::concepts::columns::service::copy_matching"
        ),
        (DifferenceReplay, Difference, "difference"),
        (IntersectionReplay, Intersection, "intersection"),
        (
            AsOfServiceReplay,
            AsOf,
            "as-of",
            "kernel.as-of",
            "ryo_operators::kernels::concepts::ordered_sets::service::as_of"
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
            "ryo_operators::kernels::concepts::columns::service::bind_projection"
        ),
        (OrderedMatchReplay, OrderedMatch, "ordered-match"),
        (RowsReplay, Rows, "rows"),
    );
    graph_worker_replays(suite, directory)
}

/// All six distinct roots of the historical worklist seed an independent frontier.
struct WorklistFrontierReplay;
impl WorkerCase for WorklistFrontierReplay {
    const OPERATION: OperationId = OperationId::new("kernel.worklist-frontier");
    const KIND: OperatorName = OperatorName::Worklist;
    const ENTRY: WorkerEntry = WorkerEntry::Batch(
        "ryo_operators::operator_catalog::concepts::worklist_traversal::service::start",
        NonZeroU64::new(6).expect("the captured worklist has six roots"),
    );
}

/// Replay graph traversal and syntax tree operations on their captured inputs.
fn graph_worker_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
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
    worker_case!(suite, directory;
        (ClosureReplay, Closure, "closure"),
        (CyclesReplay, Cycles, "cycles"),
        (FollowReplay, Follow, "follow"),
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

/// The six original tree elements with their kind, field and byte boundaries.
#[derive(serde::Deserialize)]
struct KindInput {
    /// Grammar spellings in dictionary order.
    kinds: [String; 5],
    /// Positive kind membership test.
    selected: [String; 2],
    /// Root, two nested nodes and three tokens in builder order.
    elements: [(u16, u16, u32, u32); 6],
}

/// Reproduce the captured nested syntax before selecting the worker lookup.
fn populate_kinds(storage: &mut impl TreeReadServicePort, elements: [(u16, u16, u32, u32); 6]) {
    let [root, first, token, second, left, right] = elements;
    let tree = storage.writer(6.into());
    tree.enter_node(root.0.into(), root.1.into(), root.2.into());
    tree.enter_node(first.0.into(), first.1.into(), first.2.into());
    tree.token(
        token.0.into(),
        token.1.into(),
        token.2.into(),
        token.3.into(),
    );
    tree.leave_node(first.3.into());
    tree.enter_node(second.0.into(), second.1.into(), second.2.into());
    for (kind, field, start, end) in [left, right] {
        tree.token(kind.into(), field.into(), start.into(), end.into());
    }
    tree.leave_node(second.3.into());
    tree.leave_node(root.3.into());
    let _root = tree.finished();
}

/// Reconstruct the original two-column relation independently of the answer.
fn kind_shape() -> Shape {
    Shape::from(
        [("id", CellKind::Node), ("kind", CellKind::Symbol)]
            .map(|(name, kind)| ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .to_vec(),
    )
}

/// A native read with input restoration and literal binding completed before timing.
pub(crate) struct KindBucket<Tree, Words, Tables> {
    /// Actual file and vocabulary in captured element order.
    input: Inputs<Tree>,
    /// File resources using the same word space as the predicate.
    context: Context<Words>,
    /// Independent worker table store.
    buffers: FileBuffers<Store>,
    /// Materialization policy chosen by the benchmark root.
    tables: Tables,
    /// Prepared columns in the captured order.
    shape: Shape,
    /// Positive membership test for the selected kinds.
    predicate: Scalar,
    /// Recorder and number of captured elements.
    measurement: (RecordingKit, MeasurementCount),
}

/// Materialize kind postings before the select kernel reads the temporary table.
pub(crate) struct KindBucketReplay;
impl<Tree: TreeReadServicePort, Words: InternServicePort, Tables: NativeTablesServicePort + 'static>
    ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Tables))> for KindBucketReplay
{
    const OPERATION: OperationId = OperationId::new("run.materialize-bucket");
    type Prepared = KindBucket<Tree, Words, Tables>;
    type Expected = Oracle;
    type Output<'a>
        = Result<BucketMaterialize<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, (mut tree, tables)): (RecordingKit, Words, (Tree, Tables)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data: KindInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let mut intern = |name: String| {
            u64::from(u32::from(
                dictionaries.intern(&mut dictionary, name.as_bytes().into()),
            ))
            .into()
        };
        let grammar_kinds = TestTable::vocabulary(data.kinds.map(&mut intern));
        let selected = data
            .selected
            .into_iter()
            .map(|name| Scalar::Value(CellKind::Symbol, intern(name)))
            .collect();
        let predicate = Scalar::Member(
            Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
            selected,
            Membership::Inside,
        );
        let count = MeasurementCount {
            name: "rows_in".into(),
            value: u64::try_from(data.elements.len())
                .map_err(fixtures::err)?
                .into(),
        };
        populate_kinds(&mut tree, data.elements);
        let input = Inputs {
            tables: Vec::new(),
            hosted: Vec::new(),
            closed: false,
            file: 0.into(),
            fail_next_fill: false,
            tree,
            grammar_kinds,
            grammar_fields: TestTable::vocabulary([]),
            text_policy: Vec::new(),
            extent: NativeExtent::Whole,
        };
        let context = Context {
            dictionaries,
            dictionary,
            rendered: BTreeMap::new(),
            bytes: Vec::new(),
        };
        Ok(Preparation {
            prepared: KindBucket {
                input,
                context,
                buffers: FileBuffers::from(Store::default()),
                tables,
                shape: kind_shape(),
                predicate,
                measurement: (kit, count),
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let scan = BucketScan {
            projection: NativeProjection {
                writer: WriterSlot::Source,
                shape: &state.shape,
                form: TreeForm::Elements,
                columns: &[0.into(), 1.into()],
            },
            extent: state.input.extent,
            file: state.input.file,
            source_ordinal: 0.into(),
            condition: &state.predicate,
            max_bucket_rows: BucketBudget::Unbounded,
        };
        let rows = state
            .tables
            .bind(&mut state.buffers, &state.input, &mut state.context);
        let (kit, count) = &state.measurement;
        kit.measure_with_counts(
            "operators.native.kind-bucket".into(),
            std::slice::from_ref(count),
            || rows.materialize_bucket(scan),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(BucketMaterialize::Matched(bucket)) => {
                checks.check(
                    "filtered-kind-column",
                    (bucket.column == 1.into())
                        .then_some(())
                        .ok_or_else(|| fixtures::err("expected the kind column")),
                );
                fixtures::verify(expected, Ok(NodeTable::Materialized(bucket.table)), checks);
            }
            Ok(BucketMaterialize::Empty | BucketMaterialize::Declined) => checks.check(
                "filtered-kind-column",
                Err(fixtures::err("recorded kind postings not materialized")),
            ),
            Err(fault) => checks.check("filtered-kind-column", Err(fixtures::err(fault))),
        }
    }
}

/// Restore the indexed kind selection in the original physical worker.
pub(crate) struct KindReplay<const STOP: bool>;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    const STOP: bool,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for KindReplay<STOP>
{
    const OPERATION: OperationId = OperationId::new(if STOP {
        "stop.exclude-kinds"
    } else {
        "run.select-bucket"
    });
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
            return Err(fixtures::err("expected one native kind scan"));
        }
        let input: KindInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let words = input.kinds.map(|name| {
            u64::from(u32::from(
                dictionaries.intern(&mut dictionary, name.as_bytes().into()),
            ))
        });
        let shape = kind_shape();
        let call = OperatorCall::Select(SelectArguments {
            sources: vec![op::operands::types::SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Tested(
                PlanExpression::In(ExpressionPair {
                    left: Box::new(fixtures::col_expr(SourceAlias::Unwritten, "kind")),
                    right: Box::new(PlanExpression::List(
                        input
                            .selected
                            .into_iter()
                            .map(|word| PlanExpression::Literal(PlanConstant::Text(word.into())))
                            .collect(),
                    )),
                })
                .into(),
            ),
            count: CountMark::Unmarked,
            probe: ProbeMark::Unmarked,
        });
        let columns = [0.into(), 1.into()];
        let source = PlanInput::Tree(TreeInput {
            catalog: Relation::SyntaxTree,
            form: TreeForm::Elements,
            relation: 0.into(),
            slot: 0.into(),
            columns: &columns,
        });
        populate_kinds(&mut storage, input.elements);
        let observer = kit.at_point(if STOP {
            "ryo_operators::stops::concepts::sets::service::excludes_kinds"
        } else {
            "ryo_operators::run::concepts::native_keyed::service::select_bucket"
        });
        let services = bind(observer.clone(), &storage, dictionaries.clone());
        let file_tree = (storage, services);
        let mut prepared = fixtures::restore_dictionary(
            file_tree,
            dictionaries.clone(),
            &[(&call, &[source])],
            &[shape],
            Vec::new(),
            observer,
            dictionary,
        )
        .map_err(fixtures::err)?;
        prepared.input.grammar_kinds = TestTable::vocabulary(words.map(Into::into));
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

/// Select an exact production point and the graph that exercises it.
pub(crate) trait PartitionCase {
    /// Select this independent operation from the capture.
    const OPERATION: OperationId;
    /// Exact point recorded inside the production service.
    const POINT: &'static str;
    /// Reconstruct the plan matching the expected rows.
    const GRAPH: PartitionGraph;
}
/// Check the decision to push keys into a partner.
pub(crate) struct Probe;
impl PartitionCase for Probe {
    const OPERATION: OperationId = OperationId::new("kernel.partition-probe");
    const POINT: &'static str =
        "ryo_operators::kernels::concepts::keyed::service::pair_probe_eligibility";
    const GRAPH: PartitionGraph = PartitionGraph::Ordered;
}
/// Materialize the qualifying partner keys.
pub(crate) struct Restrict;
impl PartitionCase for Restrict {
    const OPERATION: OperationId = OperationId::new("kernel.restrict-partition");
    const POINT: &'static str =
        "ryo_operators::kernels::concepts::subgraph::service::restrict_source";
    const GRAPH: PartitionGraph = PartitionGraph::Ordered;
}
/// Unwind a restricted nested antijoin.
pub(crate) struct NestedAnti;
impl PartitionCase for NestedAnti {
    const OPERATION: OperationId = OperationId::new("kernel.restricted-anti");
    const POINT: &'static str =
        "ryo_operators::kernels::concepts::restricted::service::finish_restricted_anti";
    const GRAPH: PartitionGraph = PartitionGraph::Nested;
}
/// Rebuild the selected graph outside the measured call.
pub(crate) struct PartitionReplay<P>(PhantomData<P>);
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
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
        let observer = kit.at_point(P::POINT);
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

impl<Owner: ?Sized> Counterexample<Owner> for WorkerAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        <Vec<String> as Counterexample<Owner>>::change(&mut self.names)?;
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
pub(crate) struct PackedAnswer(Oracle);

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
        Off,
    )?;
    Ok((work, data.oracle))
}

/// Transfer a completed union between a colored file frame and a request seed.
/// Each sample prepares a fresh union because ending the request consumes the seed.
pub(crate) struct WorkerFrameReplay;

impl<
    Words: InternServicePort,
    Tree: TreeReadServicePort,
    D: RunServicePort<Store> + 'static,
    Bind: FnOnce(Words, Invocation) -> Result<(Work<Tree, Words, D>, Oracle), OperatorFault>,
> ReplayCase<RecordingKit, (RecordingKit, Words, Bind)> for WorkerFrameReplay
{
    const OPERATION: OperationId = OperationId::new("worker.frame");
    type Prepared = (Work<Tree, Words, D>, RecordingKit, MeasurementCount);
    type Expected = Oracle;
    type Output<'a>
        = Result<TestTable, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, dictionaries, bind): (RecordingKit, Words, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, false, OperationId::new("union"))?;
        let (mut work, expected) = bind(dictionaries, data).map_err(fixtures::err)?;
        // The recorded union operates on catalog inputs and is the only plan node.
        if u32::from(work.node) != 0 {
            return Err(fixtures::err("union must occupy the single colored node"));
        }
        work.worker
            .set_coloring(FrameColoring::Colored(Arc::new(SlotColoring {
                node_to_slot: Box::new([FrameSlot(0)]),
                slot_count: 1_usize.into(),
                ..SlotColoring::default()
            })));
        let NodeTable::Materialized(output) = builder::execute(&mut work).map_err(fixtures::err)?
        else {
            return Err(fixtures::err("recorded union produced no file table"));
        };
        let input = MeasurementCount {
            name: "rows_in".into(),
            value: u64::try_from(usize::from(output.rows()))
                .map_err(fixtures::err)?
                .into(),
        };
        Ok(Preparation {
            prepared: (work, kit, input),
            expected,
        })
    }

    fn run((work, kit, input): &mut Self::Prepared) -> Self::Output<'_> {
        kit.measure_with_counts(
            "operators.worker.frame".into(),
            std::slice::from_ref(input),
            || {
                let node = work.node;
                let worker = &mut work.worker;
                let before = worker.counts();
                worker.protect(&[node]);
                worker.release_frame_nodes(&[node]);
                let isolated = worker.with_restricted_frame(|frame| frame.table(node));
                if !matches!(isolated, NodeTable::Absent) {
                    return Err(fixtures::err("restricted frame exposed file output"));
                }
                let NodeTable::Materialized(carried) = worker.table(node) else {
                    return Err(fixtures::err("protected output was lost"));
                };
                worker.clear_file_memo();
                let after = worker.counts();
                if after.step_runs != before.step_runs
                    || after.nodes_made != before.nodes_made
                    || !matches!(worker.table(node), NodeTable::Absent)
                {
                    return Err(fixtures::err(
                        "file cleanup retained output or reset counters",
                    ));
                }
                worker.set_coloring(FrameColoring::Identity);
                worker.seed(node, carried);
                let seeded = worker.counts();
                if seeded.step_runs != before.step_runs || seeded.nodes_made != before.nodes_made {
                    return Err(fixtures::err("seeding changed execution counts"));
                }
                worker.ended();
                let ended = worker.counts();
                if ended.step_runs != 0.into() || ended.nodes_made != 0.into() {
                    return Err(fixtures::err("file end retained execution counts"));
                }
                let NodeTable::Materialized(output) = worker.table(node) else {
                    return Err(fixtures::err("request seed did not survive file end"));
                };
                worker.request_ended();
                let cleared = worker.counts();
                if cleared.step_runs != ended.step_runs || cleared.nodes_made != ended.nodes_made {
                    return Err(fixtures::err("request cleanup changed execution counts"));
                }
                if !matches!(worker.table(node), NodeTable::Absent) {
                    return Err(fixtures::err("request seed outlived request"));
                }
                Ok(output)
            },
        )
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(table) => {
                checks.check("frame-lifetime", Ok(()));
                fixtures::verify(expected, Ok(NodeTable::Materialized(table)), checks);
            }
            Err(fault) => checks.check("frame-lifetime", Err(fault)),
        }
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
    Bind: FnOnce(Words, Invocation) -> Result<(Work<Tree, Words, D>, Oracle), OperatorFault>,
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
        let (mut prepared, expected) = bind(dictionaries, data).map_err(fixtures::err)?;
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
