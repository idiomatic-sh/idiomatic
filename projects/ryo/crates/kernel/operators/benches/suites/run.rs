//! Construct a worker driver with its installed kernel and stop services.
use fixtures::err;
use instrumentation::Off;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};
/// Construct the complete file worker driver.
pub(crate) fn run_new(bencher: divan::Bencher<'_, '_>, size: u32) {
    let kernels = builder::kernels(ryo_symbols::factory::new(Off), Off);
    let stops = ryo_operators::StopsService::new(
        ryo_operators::FunctionItems::all(),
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
                drop(std::hint::black_box(ryo_operators::RunService::new(
                    items,
                    stop_policy,
                    Off,
                )));
            }
        });
}

/// Evaluate the actual projected file rows and release the previous frame.
pub(crate) fn run_project(bencher: divan::Bencher<'_, '_>, size: u32) {
    super::kernels::measure(bencher, size, ryo_operators::OperatorName::Project);
}
/// Cover the excluded-file seam on two actual input partitions.
pub(crate) fn run_as_of_excluding(bencher: divan::Bencher<'_, '_>, size: u32) {
    use ryo_operators::{self as ops, Run as _};
    let mut work = fixtures::checked(
        crate::test_operations::workload(ops::OperatorName::AsOf, size, Off),
        "as-of operands bind",
    );
    bencher.bench_local(|| {
        fixtures::checked(
            work.driver.as_of_excluding(
                &work.plan,
                work.node,
                &[1.into()],
                &mut work.worker,
                &mut work.input,
                &mut work.context,
            ),
            "excluded-file as-of",
        );
        drop(std::hint::black_box(ops::run::service::table(
            &work.worker,
            work.node,
        )));
        ops::run::service::ended(&mut work.worker);
    });
}

use crate::{builder, fixtures, tables::TestTable};
use instrumentation::Instruments;
use ryo_operators::{self as op, NodeTable};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Run one complete captured invocation and verify its independent row answer.
pub(crate) struct UnionReplay;
impl<
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Prefix))> for UnionReplay
{
    const OPERATION: OperationId = OperationId::new("union");
    type Prepared = builder::Work<I, Tree, Words, Prefix>;
    type Expected = fixtures::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Prefix)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        fixtures::prepare(
            file_tree,
            dictionaries.clone(),
            capture,
            kit,
            false,
            <Self as ReplayCase<I, (I, Words, (Tree, Prefix))>>::OPERATION,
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
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    const PROJECT: bool,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for BoundItemReplay<PROJECT>
{
    const OPERATION: OperationId = OperationId::new(if PROJECT {
        "item.project"
    } else {
        "item.union"
    });
    type Prepared = builder::Work<ryo_replay::ComponentKit, Tree, Words, Prefix>;
    type Expected = fixtures::Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, op::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let observer = kit.component();
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        fixtures::prepare(
            file_tree,
            dictionaries.clone(),
            capture,
            observer,
            PROJECT,
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, (Tree, Bind)),
            >>::OPERATION,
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

/// Select one production entry in a physical worker workload.
pub(crate) trait PhysicalOperation<T> {
    /// Independently runnable operation.
    const ISOLATED: OperationId;
    /// The named service, or the physical item's own dispatch.
    const POINT: Option<&'static str> = None;
}
/// Select the item called by the worker.
pub(crate) struct Item;

/// Bind each operation to the worker that restores its inputs and verifies its answer.
macro_rules! physical_operation {
    ($scope:ident, $worker:ident, $operation:literal, $point:literal) => {
        #[doc = $operation]
        pub(crate) struct $scope;
        physical_operation!(@bind $scope, $worker, $operation, $point);
    };
    (@bind $scope:ident, $worker:ident, $operation:literal $(, $point:literal)?) => {
        impl PhysicalOperation<super::kernels::$worker> for $scope {
            const ISOLATED: OperationId = OperationId::new($operation);
            $(const POINT: Option<&'static str> = Some($point);)?
        }
    };
}
physical_operation!(@bind Item, BandReplay, "item.select");
physical_operation!(
    SelectionScan,
    BandReplay,
    "kernel.scan-selection",
    "ryo_operators::kernels::concepts::selection_scan::service::scan"
);
physical_operation!(@bind Item, AxisReplay, "item.axis");
physical_operation!(@bind Item, CaptureReplay, "item.capture");
physical_operation!(@bind Item, AntijoinReplay, "item.antijoin");
physical_operation!(
    FirstRows,
    ProjectReplay,
    "run.first-rows",
    "ryo_operators::run::concepts::resources::service::first_rows"
);
physical_operation!(
    AxisWalk,
    AxisReplay,
    "kernel.run-filled",
    "ryo_operators::kernels::concepts::axis::service::run_filled"
);
physical_operation!(
    Pair,
    BandReplay,
    "kernel.run-pair",
    "ryo_operators::kernels::concepts::band::service::run_pair"
);
physical_operation!(
    Projection,
    BandReplay,
    "kernel.compile-projections",
    "ryo_operators::kernels::concepts::flat_eval::service::compile_projections"
);

physical_operation!(
    ResolveInput,
    ProjectReplay,
    "run.resolve-input",
    "ryo_operators::run::concepts::inputs::service::resolve_input"
);
physical_operation!(
    Install,
    ProjectReplay,
    "run.install",
    "ryo_operators::run::service::install"
);
/// Run the measured production body below the regular kernel dispatch.
pub(crate) struct IsolatedReplay<T, Scope = Item>(std::marker::PhantomData<(T, Scope)>);
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: ReplayCase<ryo_replay::ComponentKit, (ryo_replay::ComponentKit, Words, (Tree, Prefix))>,
    Scope: PhysicalOperation<T>,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for IsolatedReplay<T, Scope>
where
    T::Expected: ryo_replay::Counterexample<Self>,
{
    const OPERATION: OperationId = Scope::ISOLATED;
    type Prepared = T::Prepared;
    type Expected = T::Expected;
    type Output<'a>
        = T::Output<'a>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let observer = Scope::POINT.map_or_else(|| kit.component(), |point| kit.at_point(point));
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        T::prepare(capture, (observer, dictionaries, file_tree))
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        T::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        T::verify(expected, actual, checks);
    }
}

/// Typed selection of one kernel call preserved by the historical worker capture.
pub(crate) trait WorkerCase {
    /// Operation selected by the replay CLI.
    const OPERATION: OperationId;
    /// Real registered operator whose arguments must match the historical invocation.
    const KIND: op::OperatorName;
    /// Select a named service span when replaying an enclosing worker service.
    const POINT: Option<&'static str> = None;
}

/// Inputs read from the pre-instrumentation worker.
#[derive(serde::Deserialize)]
struct WorkerInput {
    /// Context-specific outcomes returned by the captured syntax renderer.
    #[serde(default)]
    rendered: std::collections::BTreeMap<String, Vec<Option<String>>>,
    /// Full debug representation written by the original typed call.
    call: String,
    /// Contents of the original open source file.
    source: String,
    /// Symbol spellings in original intern order.
    symbols: Vec<String>,
    /// Original source tables in argument order.
    tables: Vec<fixtures::CapturedTable>,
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
    symbols: std::collections::BTreeMap<u32, String>,
}

/// Restore, run and observe one actual bound worker call using the component recorder.
pub(crate) struct HistoricalWorkerReplay<T>(std::marker::PhantomData<T>);
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: WorkerCase,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for HistoricalWorkerReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = builder::Work<ryo_replay::ComponentKit, Tree, Words, Prefix>;
    type Expected = WorkerAnswer;
    type Output<'a>
        = Result<
        (
            NodeTable<TestTable>,
            &'a ryo_symbols::intern::types::Dictionary,
        ),
        op::OperatorFault,
    >
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use op::OperatorCatalog as _;
        let (kit, dictionaries, (file, bind)) = kit;
        if capture.operation_count(T::OPERATION)? != 1 {
            return Err(err("expected one historical worker invocation"));
        }
        let input: WorkerInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
        let expected: WorkerAnswer =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(err)?;
        if expected.rows.is_empty()
            || expected.names.len() != expected.kinds.len()
            || expected
                .rows
                .iter()
                .any(|row| row.len() != expected.names.len())
        {
            return Err(err(
                "historical worker answer must contain complete, nonempty rows",
            ));
        }
        let catalog = op::OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off);
        let call = crate::test_operations::calls()
            .into_iter()
            .find(|call| catalog.name(call) == T::KIND)
            .ok_or_else(|| err("missing original worker call"))?;
        // A base relation has no upstream query steps, but opens its provider table directly.
        let table_count = if T::KIND == op::OperatorName::Base {
            1
        } else {
            catalog.inputs(&call).0.len()
        };
        if format!("{call:?}") != input.call || input.tables.len() != table_count {
            return Err(err(
                "typed call or its input count differs from the original capture",
            ));
        }
        let mut dictionary =
            dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
        for (id, word) in input.symbols.iter().enumerate() {
            if u32::from(dictionaries.intern(&mut dictionary, word.as_bytes().into()))
                != u32::try_from(id).map_err(err)?
            {
                return Err(err("captured dictionaries must preserve word identity"));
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
        let count = u32::try_from(tables.len()).map_err(err)?;
        let sources = (0..count)
            .map(|id| op::PlanInput::Relation(id.into()))
            .collect::<Vec<_>>();
        let observer = T::POINT.map_or_else(|| kit.component(), |point| kit.at_point(point));
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        let mut prepared = builder::using_dictionary_bound(
            file_tree,
            dictionaries.clone(),
            &[(&call, &sources)],
            &shapes,
            tables,
            observer,
            dictionary,
        )
        .map_err(err)?;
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
        use ryo_table::stored_read::interface::StoredReadServicePort as _;
        checks.check(
            "ordered-table-and-dictionary",
            actual.map_err(err).and_then(|(table, dictionary)| {
                let NodeTable::Materialized(table) = table else {
                    return Err(err("expected a materialized worker output"));
                };
                if !table.names().eq(expected.names.iter().map(String::as_str))
                    || table.rows_as_words() != expected.rows
                {
                    return Err(err(
                        "column names or returned row words differ from the historical answer",
                    ));
                }
                let reader = table.reader();
                for (ordinal, kind) in expected.kinds.iter().enumerate() {
                    let index = u32::try_from(ordinal).map_err(err)?;
                    if format!("{:?}", reader.kind(index.into())) != *kind {
                        return Err(err("returned column kinds differ"));
                    }
                }
                let count = u64::from(ryo_symbols::lookup::types::TextCount::from(dictionary));
                if count != u64::try_from(expected.symbols.len()).map_err(err)?
                    || expected.symbols.iter().any(|(&index, spelling)| {
                        u64::from(index) >= count
                            || <&[u8]>::from(ryo_symbols::lookup::types::TextBytes::from(
                                &dictionary[index.into()],
                            )) != spelling.as_bytes()
                    })
                {
                    return Err(err(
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
            $(const POINT: Option<&'static str> = Some($point);)?
            const KIND: op::OperatorName = op::OperatorName::$kind;
        }
        $suite.run_with::<HistoricalWorkerReplay<$case>,_>(&Capture::manifest(
            &$directory.join($capture),
        ),|kit|crate::fixtures::bind_scan(crate::builder::empty_tree(),kit, crate::builder::prefix))?;
    };
}

/// Register each selectable native operation with its own checked historical capture.
pub(crate) fn historical_worker_replays(
    suite: &mut ryo_replay::Suite,
    directory: &std::path::Path,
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

/// Replay graph traversal and syntax tree operations on their captured inputs.
fn graph_worker_replays(
    suite: &mut ryo_replay::Suite,
    directory: &std::path::Path,
) -> Result<(), ReplayError> {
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
        (OrderedDfsReplay, OrderedDfs, "ordered-dfs"),
        (WorklistReplay, Worklist, "worklist"),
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
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for PlacesReplay
{
    const OPERATION: OperationId = OperationId::new("run.native-places");
    type Prepared = builder::Work<ryo_replay::ComponentKit, Tree, Words, Prefix>;
    type Expected = fixtures::Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, op::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (mut storage, bind)) = kit;
        if capture.operation_count(
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, (Tree, Bind)),
            >>::OPERATION,
        )? != 1
        {
            return Err(err("expected one native projection"));
        }
        let file: FileInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(err)?,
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
        let tree = op::TreeInput {
            relation: 0.into(),
            catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
            slot: 0.into(),
            form: op::TreeForm::Places,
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
        let prefix = bind(observer.clone(), &storage);
        let file_tree = (storage, prefix);
        let mut prepared = fixtures::restore_graph_bound(
            file_tree,
            dictionaries.clone(),
            &[(
                &op::OperatorCall::Base(0.into()),
                &[op::PlanInput::Tree(tree)],
            )],
            &[shape],
            vec![fallback],
            observer,
        )
        .map_err(err)?;
        prepared.context.bytes = file.source.into_bytes();
        prepared.input.extent = op::NativeExtent::Whole;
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
fn populate_kinds(
    storage: &mut impl ryo_tree::tree_read::interface::TreeReadServicePort,
    elements: [(u16, u16, u32, u32); 6],
) {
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

/// Restore the indexed kind selection in the original physical worker.
pub(crate) struct KindReplay<const STOP: bool>;
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    const STOP: bool,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for KindReplay<STOP>
{
    const OPERATION: OperationId = OperationId::new(if STOP {
        "stop.exclude-kinds"
    } else {
        "run.select-bucket"
    });
    type Prepared = builder::Work<ryo_replay::ComponentKit, Tree, Words, Prefix>;
    type Expected = fixtures::Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, op::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (mut storage, bind)) = kit;
        if capture.operation_count(
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, (Tree, Bind)),
            >>::OPERATION,
        )? != 1
        {
            return Err(err("expected one native kind scan"));
        }
        let input: KindInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(err)?,
        )?;
        let mut dictionary =
            dictionaries.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
        let words = input.kinds.map(|name| {
            u64::from(u32::from(
                dictionaries.intern(&mut dictionary, name.as_bytes().into()),
            ))
        });
        let shape = Shape::from(
            [("id", CellKind::Node), ("kind", CellKind::Symbol)]
                .map(|(name, kind)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind,
                })
                .to_vec(),
        );
        let call = op::OperatorCall::Select(op::SelectArguments {
            sources: vec![op::SelectSource {
                step: 0.into(),
                alias: op::SourceAlias::Unwritten,
            }],
            columns: op::SelectedColumns::All,
            condition: op::RowCondition::Tested(
                op::PlanExpression::In(op::ExpressionPair {
                    left: Box::new(fixtures::col_expr(op::SourceAlias::Unwritten, "kind")),
                    right: Box::new(op::PlanExpression::List(
                        input
                            .selected
                            .into_iter()
                            .map(|word| {
                                op::PlanExpression::Literal(op::PlanConstant::Text(word.into()))
                            })
                            .collect(),
                    )),
                })
                .into(),
            ),
            count: op::CountMark::Unmarked,
            probe: op::ProbeMark::Unmarked,
        });
        let columns = [0.into(), 1.into()];
        let source = op::PlanInput::Tree(op::TreeInput {
            catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
            form: op::TreeForm::Elements,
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
        let prefix = bind(observer.clone(), &storage);
        let file_tree = (storage, prefix);
        let mut prepared = builder::using_dictionary_bound(
            file_tree,
            dictionaries.clone(),
            &[(&call, &[source])],
            &[shape],
            Vec::new(),
            observer,
            dictionary,
        )
        .map_err(err)?;
        prepared.input.grammar_kinds = TestTable::vocabulary(words.map(Into::into));
        prepared.input.extent = op::NativeExtent::Whole;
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

/// Observe whether the small driver can restrict its ordered partner.
pub(crate) struct PartitionReplay<const RESTRICT: bool>;
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    const RESTRICT: bool,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for PartitionReplay<RESTRICT>
{
    const OPERATION: OperationId = OperationId::new(if RESTRICT {
        "kernel.restrict-partition"
    } else {
        "kernel.partition-probe"
    });
    type Prepared = builder::Work<ryo_replay::ComponentKit, Tree, Words, Prefix>;
    type Expected = fixtures::Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, op::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use fixtures::{partition_work, validate_oracle};
        let (kit, dictionaries, (file, bind)) = kit;
        if capture.operation_count(
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, (Tree, Bind)),
            >>::OPERATION,
        )? != 1
        {
            return Err(err("expected a single partition probe"));
        }
        let input = serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
        let expected = validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(err)?,
        )?;
        let observer = kit.at_point(if RESTRICT {
            "ryo_operators::kernels::concepts::subgraph::service::restrict_source"
        } else {
            "ryo_operators::kernels::concepts::keyed::service::pair_probe_eligibility"
        });
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        let prepared = partition_work(file_tree, dictionaries.clone(), input, observer)?;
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

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for WorkerAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        <Vec<String> as ryo_replay::Counterexample<Owner>>::change(&mut self.names)?;
        Ok(())
    }
}

use crate::tables::Store;
use instrumentation::MeasurementCount;
use ryo_operators::{FileBuffers, worker_write::interface::WorkerWriteServicePort as _};
use ryo_table::{
    answer_write::interface::AnswerWriteServicePort as AnswerWrite,
    fill_writer::interface::FillWriterServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        errors::TableError,
        types::{AnswerLocation, PackedColumn},
    },
    table_fill::interface::TableFillServicePort as TableFill,
    table_write::interface::TableWriteServicePort as TableWrite,
    worker_tables::interface::WorkerTablesServicePort as _,
};

/// This workflow point times only the pack call. The benchmark owns the clock.
const PACK: &str = "operators.worker.loan.pack";

/// One restored union output, ready for transport.
pub(crate) struct Transfer {
    /// Worker from the original union.
    worker: FileBuffers<Store>,
    /// Physical layout prepared before the clock.
    layout: Shape,
    /// Validated input to the measured call.
    source: TestTable,
    /// Selected by the benchmark root.
    kit: ryo_replay::RecordingKit,
    /// Actual work in the source, independent of the archived answer.
    input: MeasurementCount,
}

/// Preserve the captured dimensions and challenge one physical cell in audit mode.
#[derive(PartialEq, Eq)]
pub(crate) struct PackedAnswer(fixtures::Oracle);

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for PackedAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        let word = self
            .0
            .columns
            .iter_mut()
            .flatten()
            .next()
            .ok_or_else(|| err("missing union cells"))?;
        <u64 as ryo_replay::Counterexample<Owner>>::change(word)
    }
}

/// Derived identity transport of each corpus's recorded union. This measures
/// the loan with the local collaborator. Adapter costs are measured separately
/// in the store crate's production packing benchmarks.
pub(crate) struct WorkerWriteReplay;

impl<Words: ryo_symbols::intern::interface::InternServicePort>
    ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words)> for WorkerWriteReplay
{
    const OPERATION: OperationId = OperationId::new("worker.pack");
    type Prepared = Transfer;
    type Expected = PackedAnswer;
    type Output<'a> = (&'a mut Transfer, Result<TestTable, TableError>);

    fn prepare(
        capture: &Capture,
        (kit, dictionaries): (ryo_replay::RecordingKit, Words),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, false, OperationId::new("union"))?;
        let sources = (0..data.shapes.len()).map(|ordinal| op::PlanInput::Supplied(ordinal.into()));
        let mut prepared = builder::restore(
            builder::empty_tree(),
            dictionaries,
            &data.call,
            sources,
            &data.shapes,
            data.tables,
            Off,
        )
        .map_err(err)?;
        let expected = data.oracle;
        let NodeTable::Materialized(output) = builder::execute(&mut prepared).map_err(err)? else {
            return Err(err("recorded union produced no table"));
        };
        let mut worker = prepared.worker;
        ryo_operators::run::service::ended(&mut worker);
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
        let columns = Vec::try_from(output).map_err(|_shared| err("union still shared"))?;
        for column in columns {
            TableFill::column(&mut fill, column);
        }
        let validated = fill.filled().map_err(err)?;
        let source = worker.as_ref().bound(&validated);
        if worker.writes().columns(&source).width() != shape.as_ref().len().into() {
            return Err(err("restored worker width differs from the union schema"));
        }
        let input = MeasurementCount {
            name: "rows_in".into(),
            value: u64::try_from(usize::from(source.rows()))
                .map_err(err)?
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
                    .ok_or_else(|| err("packed columns differ from the recorded union")),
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
            Err(fault) => checks.check("ordered-cell-words", Err(err(fault))),
        }
    }
}

/// Synthetic answer writing has no captured source positions. Cross-check the
/// answer writer with a separately populated plain row writer before timing.
pub(crate) fn worker_write_answers(bencher: divan::Bencher<'_, '_>, size: u32) {
    let mut worker = FileBuffers::from(Store::<false>::default());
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
