//! Worker dispatch must honor the caller's choice for every unary writer mode.
use super::interface::{OccurrenceSink, UnaryBindingServicePort};
use super::service::UnaryBindingService;
use super::types::{UnaryContext, UnaryScratch, UnaryStep};
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::execution_policies::service_test;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::graph_read_binding::interface::{
    GraphReadBindingServicePort, GraphReaderServicePort,
};
use crate::kernels::concepts::graph_read_binding::types::{GraphBuffers, GraphInput, GraphRequest};
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::unary_binding::interface::ProjectionBinding;
use crate::kernels::concepts::unary_dispatch::interface::UnaryDispatchServicePort;
use crate::kernels::concepts::unary_loan::interface::UnaryInputsServicePort as _;
use crate::kernels::schema::GraphScratch;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::concepts::capture_dictionary::interface::{
    CaptureDictionaryService, CaptureTraversal,
};
use crate::operator_catalog::concepts::capture_walk::interface::CaptureWalkService;
use crate::operator_catalog::concepts::capture_walk::interface::CaptureWalkServicePort;
use crate::operator_catalog::concepts::capture_walk::types::{
    PathFragment, PatternFragment, SlotRange,
};
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkService;
use crate::operator_catalog::concepts::occurrence_sink::interface::OccurrenceSinkServicePort;
use crate::operator_catalog::concepts::occurrence_sink::types::{OccurrenceRow, SourceInterval};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::SourceMatchesArguments;
use crate::operator_catalog::types::{OperatorCall, OperatorName, RenderSyntaxArguments};
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::DistinctRows;
use crate::run::concepts::row_groups::service_test::{self as grouping, Projection};
use crate::run::service_test::Calls;
use crate::run::types::NodeTable;
use crate::test_operations;
use crate::test_tables::TestTable;
use crate::test_tables::TestWriter;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use regex::bytes::Regex;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, Count};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::table_write::interface::TableWriteServicePort;
use std::marker::PhantomData;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone)]
struct RefuseUnary<G, Graph>(
    Arc<AtomicUsize>,
    G,
    OperatorName,
    Graph,
    CaptureDictionaryService<CaptureWalkService>,
    OccurrenceSinkService,
);
impl<G: RowGroupsServicePort, Graph> GroupWorkerServicePort for RefuseUnary<G, Graph> {
    type Groups = G;
    fn row_groups(&self) -> &Self::Groups {
        &self.1
    }
}

impl<G, Graph> ObservationServicePort for RefuseUnary<G, Graph> {
    type Kit = Off;
    fn operation_observer(&self) -> &Off {
        &Off
    }
}

struct Refusal<W>(OperatorName, PhantomData<W>);
impl<G: RowGroupsServicePort + ProjectionBinding, Graph: GraphIndexBindingServicePort>
    UnaryBindingServicePort for RefuseUnary<G, Graph>
{
    type Dictionary = CaptureDictionaryService<CaptureWalkService>;
    type Occurrences = OccurrenceSinkService;
    fn capture_dictionary(&self) -> &Self::Dictionary {
        &self.4
    }
    fn occurrence_sink(&self) -> &Self::Occurrences {
        &self.5
    }
    type Graph = Graph;
    fn graph_reads(&self) -> &Self::Graph {
        &self.3
    }

    type Dispatch<'scan, Source, File, Writer>
        = Refusal<Writer>
    where
        Self: 'scan,
        Source: TableReadServicePort + 'scan,
        File: FileResourcesServicePort + 'scan,
        Writer: RowWriteServicePort + 'scan;
}

impl<'scan, Source, File, W, G, Graph>
    From<(
        &'scan RefuseUnary<G, Graph>,
        &'scan Source,
        &'scan mut File,
        &'scan mut W,
        UnaryScratch<'scan>,
    )> for Refusal<W>
{
    fn from(
        (selection, _, _, _, _): (
            &'scan RefuseUnary<G, Graph>,
            &'scan Source,
            &'scan mut File,
            &'scan mut W,
            UnaryScratch<'scan>,
        ),
    ) -> Self {
        assert_eq!(selection.0.fetch_add(1, Ordering::Relaxed), 0);
        Self(selection.2, PhantomData)
    }
}

impl<W: RowWriteServicePort> UnaryDispatchServicePort for Refusal<W> {
    type Writer = W;
    fn render(self, _: &RenderSyntaxArguments, _: &Shape) -> Result<(), OperatorFault>
    where
        W: TableWriteServicePort,
    {
        Err(OperatorFault::WrongBinding)
    }
    fn columns(self, step: UnaryStep<'_>, _: &Shape) -> Result<(), OperatorFault>
    where
        W: TableWriteServicePort,
    {
        assert!(matches!(
            step.operation,
            OperatorCall::Extend(_) | OperatorCall::Order(_)
        ));
        Err(OperatorFault::WrongBinding)
    }
    fn rows(self, step: UnaryStep<'_>, _: &UnaryContext<'_>) -> Result<(), OperatorFault> {
        assert!(matches!(
            (self.0, step.operation),
            (OperatorName::Project, OperatorCall::Project(_))
                | (OperatorName::Closure, OperatorCall::Closure(_))
                | (OperatorName::Follow, OperatorCall::Follow(_))
                | (OperatorName::Cycles, OperatorCall::Cycles(_))
        ));
        Err(OperatorFault::WrongBinding)
    }
}

pub(crate) fn run(
    kind: OperatorName,
    unary: impl UnaryBindingServicePort + Clone + Send + Sync,
) -> Result<NodeTable<TestTable>, OperatorFault> {
    service_test::configured(
        kind,
        4,
        crate::run::concepts::native_keyed::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(Off),
        ),
        crate::kernels::concepts::axis::factory::new(Off),
        unary,
    )
}

#[test]
fn selected_unary_controls_lazy_columnar_reordered_and_rendered_output() {
    for kind in [
        OperatorName::Project,
        OperatorName::Extend,
        OperatorName::Order,
        OperatorName::RenderSyntax,
    ] {
        let native = super::factory::new(
            Off,
            ryo_symbols::factory::new(Off),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            crate::kernels::concepts::graph_index_binding::factory::new(
                Off,
                crate::kernels::concepts::graph_read_binding::factory::new(Off),
            ),
            CaptureDictionaryService(CaptureWalkService::default()),
            OccurrenceSinkService::default(),
        );
        let NodeTable::Materialized(table) = run(kind, native).unwrap() else {
            panic!("{kind:?} must emit all four source rows");
        };
        let rows = table.rows_as_words();
        assert_eq!(rows.len(), 4, "{kind:?}");
        if kind == OperatorName::Project {
            assert_eq!(rows, [[0, 0], [0, 1], [1, 2], [1, 3]]);
        } else {
            assert_eq!(
                rows.iter().map(|row| row[0]).collect::<Vec<_>>(),
                [0, 1, 2, 3]
            );
        }
        let calls = Arc::new(AtomicUsize::default());
        assert!(
            matches!(
                run(
                    kind,
                    RefuseUnary(
                        Arc::clone(&calls),
                        crate::run::concepts::row_groups::factory::new(
                            Off,
                            ProjectWriter::default()
                        ),
                        kind,
                        crate::kernels::concepts::graph_index_binding::factory::new(
                            Off,
                            crate::kernels::concepts::graph_read_binding::factory::new(Off)
                        ),
                        CaptureDictionaryService(CaptureWalkService::default()),
                        OccurrenceSinkService::default(),
                    )
                ),
                Err(OperatorFault::WrongBinding)
            ),
            "{kind:?}"
        );
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}

#[test]
fn projection_gathers_only_rows_returned_by_the_installed_grouping_policy() {
    let (grouping, calls) = grouping::traced(Projection::FirstTwo);
    let kit = Recorder::default();
    let selected = super::factory::new(
        kit.clone(),
        ryo_symbols::factory::new(Off),
        grouping,
        crate::kernels::concepts::graph_index_binding::factory::new(
            kit.clone(),
            crate::kernels::concepts::graph_read_binding::factory::new(kit.clone()),
        ),
        CaptureDictionaryService(CaptureWalkService::default()),
        OccurrenceSinkService::default(),
    );
    for (expected_calls, worker) in [(1, selected.clone()), (2, selected)] {
        let NodeTable::Materialized(table) = run(OperatorName::Project, worker).unwrap() else {
            panic!("project should publish the selected rows");
        };
        assert_eq!(table.rows_as_words(), [[0, 0], [0, 1]]);
        assert_eq!(calls.projections.load(Ordering::Relaxed), expected_calls);
        assert_eq!(calls.first_rows.load(Ordering::Relaxed), expected_calls);
    }
    let snapshot = kit.snapshot().expect("worker projection closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::collections::operators::project::item::project"];
    assert_eq!(point.calls, 2);
}

#[test]
fn aggregate_partitions_use_the_installed_grouping_policy() {
    let (grouping, calls) = grouping::traced(Projection::All);
    let selected = super::factory::new(
        Off,
        ryo_symbols::factory::new(Off),
        grouping,
        crate::kernels::concepts::graph_index_binding::factory::new(
            Off,
            crate::kernels::concepts::graph_read_binding::factory::new(Off),
        ),
        CaptureDictionaryService(CaptureWalkService::default()),
        OccurrenceSinkService::default(),
    );
    let NodeTable::Materialized(table) = run(OperatorName::GroupCount, selected).unwrap() else {
        panic!("group count should publish two keys")
    };
    assert_eq!(table.rows_as_words(), [[0, 1], [1, 1]]);
    // Four distinct-key probes and one accumulator lookup for each of the two groups.
    assert_eq!(calls.position.load(Ordering::Relaxed), 6);
    assert_eq!(calls.data.load(Ordering::Relaxed), 2);
}

#[test]
fn graph_items_use_the_selected_dispatch_once_and_propagate_its_refusal() {
    for kind in [
        OperatorName::Closure,
        OperatorName::Follow,
        OperatorName::Cycles,
    ] {
        let calls = Arc::new(AtomicUsize::default());
        let selection = RefuseUnary(
            Arc::clone(&calls),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            kind,
            crate::kernels::concepts::graph_index_binding::factory::new(
                Off,
                crate::kernels::concepts::graph_read_binding::factory::new(Off),
            ),
            CaptureDictionaryService(CaptureWalkService::default()),
            OccurrenceSinkService::default(),
        );
        assert!(
            matches!(run(kind, selection), Err(OperatorFault::WrongBinding)),
            "{kind:?}"
        );
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}

#[test]
fn unary_graph_reads_use_the_observer_selected_for_the_scan() {
    for (kind, point) in [
        (OperatorName::Closure, "operators.kernel.closure.adjacency"),
        (OperatorName::Follow, "operators.kernel.closure.adjacency"),
        (
            OperatorName::Cycles,
            "ryo_operators::operator_catalog::collections::operators::cycles::item::run",
        ),
    ] {
        let kit = Recorder::default();
        let unary = super::factory::new(
            kit.clone(),
            ryo_symbols::factory::new(Off),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            crate::kernels::concepts::graph_index_binding::factory::new(
                kit.clone(),
                crate::kernels::concepts::graph_read_binding::factory::new(kit.clone()),
            ),
            CaptureDictionaryService(CaptureWalkService::default()),
            OccurrenceSinkService::default(),
        );
        let result = run(kind, unary).expect("graph scan succeeds");
        if kind == OperatorName::Closure {
            let NodeTable::Materialized(rows) = result else {
                panic!("closure should publish the two distinct edges");
            };
            assert_eq!(rows.rows_as_words(), [[0, 1], [2, 3]]);
        } else {
            assert!(matches!(result, NodeTable::Empty), "{kind:?}");
        }
        let snapshot = kit.snapshot().expect("graph scan closed");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        assert_eq!(points[point].calls, 1, "{kind:?}");
        let validation = points
            .get("ryo_operators::kernels::concepts::graph_index_binding::service::component_edges");
        assert_eq!(
            validation.map(|span| span.calls),
            (kind == OperatorName::Cycles).then_some(1)
        );
    }
}

fn check(
    service: &(
         impl UnaryBindingServicePort<
        Kit = Recorder,
        Dictionary = CaptureDictionaryService<Skip>,
        Occurrences = Reject,
    > + Clone
         + Send
         + Sync
     ),
    walks: &Arc<AtomicUsize>,
    matches: &Arc<AtomicUsize>,
) {
    const CLOSURE: &str =
        "ryo_operators::operator_catalog::collections::operators::closure::item::run";
    assert_eq!(service.operation_observer(), &Calls(CLOSURE, 0));
    let NodeTable::Materialized(output) = run(OperatorName::Closure, service.clone()).unwrap()
    else {
        panic!("missing closure rows")
    };
    assert_eq!(output.rows_as_words(), [[0, 1], [2, 3]]);
    assert_eq!(service.operation_observer(), &Calls(CLOSURE, 1));
    assert_eq!(service.capture_dictionary(), &Visits(0));
    assert_eq!(service.occurrence_sink(), &Visits(0));
    assert!(Arc::ptr_eq(&service.capture_dictionary().0.0, walks));
    assert!(Arc::ptr_eq(&service.occurrence_sink().0, matches));
    assert!(matches!(
        run(OperatorName::Capture, service.clone()),
        Ok(NodeTable::Empty)
    ));
    let visits = walks.load(Ordering::Relaxed);
    assert!(visits > 0);
    assert_eq!(matches.load(Ordering::Relaxed), 0);
    assert!(matches!(
        run(OperatorName::SourceMatches, service.clone()),
        Err(OperatorFault::WrongBinding)
    ));
    assert_eq!(matches.load(Ordering::Relaxed), 1);
    assert_eq!(service.occurrence_sink(), &Visits(1));
    assert_eq!(service.capture_dictionary(), &Visits(visits));
    assert_eq!(walks.load(Ordering::Relaxed), visits);
}

#[test]
fn graph_observer_capture_traversal_and_occurrence_sink_are_independent() {
    let walks = Arc::new(AtomicUsize::new(0));
    let matches = Arc::new(AtomicUsize::new(0));
    let graph = Recorder::default();
    let scan = Recorder::default();
    check(
        &super::factory::new(
            scan.clone(),
            ryo_symbols::factory::new(Off),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            crate::kernels::concepts::graph_index_binding::factory::new(
                graph.clone(),
                crate::kernels::concepts::graph_read_binding::factory::new(graph.clone()),
            ),
            CaptureDictionaryService(Skip(Arc::clone(&walks))),
            Reject(Arc::clone(&matches)),
        ),
        &walks,
        &matches,
    );
    let current = std::thread::current().id();
    let scan = scan.snapshot().unwrap();
    let graph = graph.snapshot().unwrap();
    let scan = &scan.threads[&current].points;
    let graph = &graph.threads[&current].points;
    let item = "ryo_operators::operator_catalog::collections::operators::closure::item::run";
    assert_eq!(scan[item].calls, 1);
    assert!(!graph.contains_key(item));
    for point in [
        "operators.kernel.closure.adjacency",
        "ryo_operators::kernels::concepts::graph_index_binding::service::write_graph",
        "ryo_operators::kernels::concepts::graph_read_binding::service::read",
    ] {
        assert_eq!(graph[point].calls, 1);
        assert!(!scan.contains_key(point));
    }
}

#[derive(Clone)]
struct RefuseGraph(Arc<AtomicUsize>);

impl GraphReadBindingServicePort for RefuseGraph {
    type Kit = Off;
    fn observer(&self) -> &Off {
        &Off
    }
    type Reader<'a, 'r: 'a, T: TableColumnsServicePort + 'r> = RefusingReader<'a, T::Cursor<'r>>;
}

struct RefusingReader<'a, C>(&'a AtomicUsize, PhantomData<C>);

impl<'a, 'r: 'a, T: TableColumnsServicePort + 'r> From<(&'a RefuseGraph, &'r T, GraphBuffers<'a>)>
    for RefusingReader<'a, T::Cursor<'r>>
{
    fn from((binding, _, _): (&'a RefuseGraph, &'r T, GraphBuffers<'a>)) -> Self {
        Self(&binding.0, PhantomData)
    }
}

impl<C: ColumnReadServicePort> GraphReaderServicePort for RefusingReader<'_, C> {
    type Cursor = C;
    fn read(self, request: GraphRequest<'_>) -> Result<GraphInput<C>, TableError> {
        assert_eq!(self.0.fetch_add(1, Ordering::Relaxed), 0);
        assert_eq!(request.start.as_ref(), "parent");
        assert_eq!(request.end.as_ref(), "child");
        assert_eq!(request.partitions, []);
        Err(TableError::NoSuchColumn {
            name: "selected-reader".to_owned().into(),
            shape: request.shape.clone(),
        })
    }
}

#[test]
fn native_unary_dispatch_propagates_the_selected_graph_readers_error_once() {
    for kind in [
        OperatorName::Closure,
        OperatorName::Follow,
        OperatorName::Cycles,
    ] {
        let calls = Arc::new(AtomicUsize::default());
        let unary = super::factory::new(
            Off,
            ryo_symbols::factory::new(Off),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            crate::kernels::concepts::graph_index_binding::factory::new(
                Off,
                RefuseGraph(Arc::clone(&calls)),
            ),
            CaptureDictionaryService(CaptureWalkService::default()),
            OccurrenceSinkService::default(),
        );
        assert_eq!(
            run(kind, unary).err(),
            Some(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: "selected-reader".to_owned().into(),
                shape: test_operations::schema(),
            }))),
            "{kind:?}"
        );
        assert_eq!(calls.load(Ordering::Relaxed), 1, "{kind:?}");
    }
}

/// Build the same unary worker the production binding uses, preserving concrete test types.
pub(crate) fn worker<I, W>(
    words: W,
    kit: I,
) -> impl UnaryBindingServicePort<Kit = I> + BindingWordsServicePort<Words = W>
where
    I: Instruments,
    W: InternServicePort,
{
    super::factory::new(
        kit.clone(),
        words,
        crate::run::concepts::row_groups::factory::new(kit.clone(), ProjectWriter::default()),
        crate::kernels::concepts::graph_index_binding::factory::new(
            kit.clone(),
            crate::kernels::concepts::graph_read_binding::factory::new(kit),
        ),
        CaptureDictionaryService(CaptureWalkService::default()),
        OccurrenceSinkService::default(),
    )
}

#[test]
fn selected_projection_can_refuse_before_grouping() {
    let (groups, calls) = grouping::traced(Projection::Refuse);
    let worker = super::factory::new(
        Off,
        ryo_symbols::factory::new(Off),
        groups,
        crate::kernels::concepts::graph_index_binding::factory::new(
            Off,
            crate::kernels::concepts::graph_read_binding::factory::new(Off),
        ),
        CaptureDictionaryService(CaptureWalkService::default()),
        OccurrenceSinkService::default(),
    );
    assert!(matches!(
        run(OperatorName::Project, worker),
        Err(OperatorFault::WrongBinding)
    ));
    assert_eq!(calls.projections.load(Ordering::Relaxed), 1);
    assert_eq!(calls.first_rows.load(Ordering::Relaxed), 0);
}

#[test]
fn binding_preserves_the_same_worker_source_and_exclusive_buffers() {
    let mut work = test_operations::workload(OperatorName::Project, 2, Off).unwrap();
    let owner = worker(work.context.dictionaries.clone(), Off);
    let source = work.input.tables[0].reader();
    let mut writer = TestWriter::new(&crate::test_dispatch::numeric_shape(1));
    let mut graph = GraphScratch::default();
    let mut projected = DistinctRows::default();
    let mut numbers = Vec::new();
    let file_address = ptr::from_ref(&work.context);
    let writer_address = ptr::from_ref(&writer);
    let graph_address = ptr::from_ref(&graph);
    let projected_address = ptr::from_ref(&projected);
    let numbers_address = ptr::from_ref(&numbers);
    let dispatch = UnaryBindingService::from((
        &owner,
        &source,
        &mut work.context,
        &mut writer,
        UnaryScratch {
            graph: &mut graph,
            projected: &mut projected,
            numbers: &mut numbers,
        },
    ));
    let inputs = dispatch.into_inputs();
    assert!(ptr::eq(inputs.owner, ptr::from_ref(&owner)));
    assert!(ptr::eq(inputs.source, ptr::from_ref(&source)));
    assert!(ptr::eq(inputs.file, file_address));
    assert!(ptr::eq(inputs.writer, writer_address));
    assert!(ptr::eq(inputs.scratch.graph, graph_address));
    assert!(ptr::eq(inputs.scratch.projected, projected_address));
    assert!(ptr::eq(inputs.scratch.numbers, numbers_address));
}

#[derive(Clone, Debug)]
struct Skip(Arc<AtomicUsize>);
struct SkipWalk<'a>(&'a Skip);
impl CaptureTraversal for Skip {
    type Walk<'a, Visit>
        = SkipWalk<'a>
    where
        Visit: FnMut(&[SlotRange]);
}
impl<'a, V>
    From<(
        &'a Skip,
        PathFragment<'a>,
        PathFragment<'a>,
        &'a mut Vec<SlotRange>,
        V,
    )> for SkipWalk<'a>
{
    fn from(
        (skip, _, _, _, _): (
            &'a Skip,
            PathFragment<'a>,
            PathFragment<'a>,
            &'a mut Vec<SlotRange>,
            V,
        ),
    ) -> Self {
        Self(skip)
    }
}
impl CaptureWalkServicePort for SkipWalk<'_> {
    fn walk(&mut self, _: PatternFragment<'_>, _: Count) {
        let _previous = self.0.0.fetch_add(1, Ordering::Relaxed);
    }
}
#[derive(Clone, Debug)]
struct Reject(Arc<AtomicUsize>);
struct Rejected<'a>(&'a Reject);
impl OccurrenceSink for Reject {
    type Session<'a, F: FileResourcesServicePort + 'a, E>
        = Rejected<'a>
    where
        E: FnMut(&[CellWord]) -> Result<(), OperatorFault>;
}
impl<'a, F, E> From<(&'a Reject, &'a Regex, &'a mut F, E)> for Rejected<'a> {
    fn from((reject, _, _, _): (&'a Reject, &'a Regex, &'a mut F, E)) -> Self {
        Self(reject)
    }
}
impl OccurrenceSinkServicePort for Rejected<'_> {
    fn occurrences(
        self,
        _: &SourceMatchesArguments,
        _: SourceInterval<'_>,
        _: OccurrenceRow<'_>,
    ) -> Result<(), OperatorFault> {
        let _previous = self.0.0.fetch_add(1, Ordering::Relaxed);
        Err(OperatorFault::WrongBinding)
    }
}
#[derive(Debug)]
struct Visits(usize);
impl PartialEq<Visits> for CaptureDictionaryService<Skip> {
    fn eq(&self, other: &Visits) -> bool {
        self.0.0.load(Ordering::Relaxed) == other.0
    }
}
impl PartialEq<Visits> for Reject {
    fn eq(&self, other: &Visits) -> bool {
        self.0.load(Ordering::Relaxed) == other.0
    }
}
