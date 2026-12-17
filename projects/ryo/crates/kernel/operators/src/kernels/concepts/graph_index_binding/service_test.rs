//! Verify graph loans through the worker selected at the public composition point.
use super::interface::{
    ComponentEdgesServicePort, GraphIndexBindingServicePort, GraphIndexServicePort,
    GraphPublishServicePort, SeededWalkServicePort,
};
use crate::compare::types::Scalar;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::kernels::concepts::graph_read_binding::interface_test as graph_reads;
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::seeded_projection::{
    factory as projection, interface::SeededProjectionServicePort as _,
};
use crate::kernels::concepts::storage::schema::{DirectedEdge, GraphFault};
use crate::kernels::concepts::unary_binding;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::concepts::capture_dictionary;
use crate::operator_catalog::concepts::capture_walk;
use crate::operator_catalog::concepts::occurrence_sink;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::OperatorName;
use crate::run::service_test::ScanRecorder;
use crate::run::types::NodeTable;
use crate::test_dispatch;
use crate::test_operations;
use crate::test_tables::TestTable;
use crate::test_tables::{Store, TestWriter};
use instrumentation::Instruments as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellKind::{File, Flag, Node, Number, Span, Symbol};
use ryo_table::table::types::{CellWord, ColumnName, RowCount};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Clone)]
struct Alternate(Arc<AtomicUsize>, Option<CellWord>);

impl GraphIndexBindingServicePort for Alternate {
    type Kit = Off;
    fn observer(&self) -> &Off {
        &Off
    }
    type State = CellWord;
    type Index<'a, 'r: 'a, T: TableColumnsServicePort + 'r> = SelectedIndex<'a, 'r, T>;
    type Edges<'a, T: TableColumnsServicePort + 'a> = Cycle<'a>;
    type Walk<'a, C: ColumnReadServicePort + 'a, F: FnMut(CellWord)> = SelectedWalk<'a, C, F>;
    type Publish<'a, C: ColumnReadServicePort + 'a, W: RowWriteServicePort + 'a> =
        SelectedWalk<'a, C, &'a mut W>;
}

struct SelectedIndex<'a, 'r, T>(&'a Alternate, &'r T);
impl<'a, 'r, T> From<(&'a Alternate, &'r T, &'a mut GraphScratch)> for SelectedIndex<'a, 'r, T> {
    fn from((binding, source, _): (&'a Alternate, &'r T, &'a mut GraphScratch)) -> Self {
        Self(binding, source)
    }
}
impl<'r, T: TableColumnsServicePort> GraphIndexServicePort for SelectedIndex<'_, 'r, T> {
    type State = CellWord;
    type Cursor = T::Cursor<'r>;
    fn index_graph(
        self,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        _: Destinations,
    ) -> Result<GraphColumns<Self::Cursor, CellWord>, GraphFault> {
        let Self(Alternate(calls, origin), source) = self;
        assert_eq!(calls.fetch_add(1, Ordering::Relaxed), 0);
        assert_eq!(endpoints.start.as_ref(), "parent");
        assert_eq!(endpoints.end.as_ref(), "child");
        assert_eq!(partitions, []);
        let Some(state) = *origin else {
            return Err(GraphFault::Table(TableError::NoSuchColumn {
                name: "selected-index".to_owned().into(),
                shape: shape.clone(),
            }));
        };
        assert_eq!(shape, &test_operations::schema());
        Ok(GraphColumns {
            state,
            destination: source.column(2.into()),
            keys: Vec::new().into(),
            endpoints: [Node; 2],
        })
    }
}
struct Cycle<'a>(&'a AtomicUsize);
impl<'a, T> From<(&'a Alternate, &'a T)> for Cycle<'a> {
    fn from((binding, _): (&'a Alternate, &'a T)) -> Self {
        Self(&binding.0)
    }
}
impl ComponentEdgesServicePort for Cycle<'_> {
    fn component_edges(
        self,
        endpoints: Endpoints<'_>,
        shape: &Shape,
    ) -> Result<impl Iterator<Item = DirectedEdge>, GraphFault> {
        assert_eq!(self.0.fetch_add(1, Ordering::Relaxed), 0);
        assert_eq!(endpoints.start.as_ref(), "parent");
        assert_eq!(endpoints.end.as_ref(), "child");
        assert_eq!(shape, &test_operations::schema());
        Ok([(2_u64, 3_u64), (3, 2)]
            .into_iter()
            .map(|(from, to)| DirectedEdge::from((CellWord::from(from), CellWord::from(to)))))
    }
}
struct SelectedWalk<'a, C, F>(&'a GraphColumns<C, CellWord>, F);

impl<'a, C, F>
    From<(
        &'a Alternate,
        &'a GraphColumns<C, CellWord>,
        &'a mut GraphScratch,
        F,
    )> for SelectedWalk<'a, C, F>
{
    fn from(
        (_, columns, _, sink): (
            &'a Alternate,
            &'a GraphColumns<C, CellWord>,
            &'a mut GraphScratch,
            F,
        ),
    ) -> Self {
        Self(columns, sink)
    }
}
impl<C: ColumnReadServicePort, F: FnMut(CellWord)> SeededWalkServicePort
    for SelectedWalk<'_, C, F>
{
    fn reachable_from(self, partition: &[CellWord], origin: CellWord) -> Result<(), GraphFault> {
        let Self(columns, mut emit) = self;
        assert_eq!(partition, []);
        if origin == columns.state {
            emit(columns.destination.at(0.into()));
        }
        Ok(())
    }
}
impl<C: ColumnReadServicePort, W: RowWriteServicePort> GraphPublishServicePort
    for SelectedWalk<'_, C, &mut W>
{
    fn write_graph(self, destinations: Destinations) -> Result<(), GraphFault> {
        let Self(columns, writer) = self;
        let destination = columns.destination.at(0.into());
        let origin = match destinations {
            Destinations::Reachable => columns.state,
            Destinations::Fixed => destination,
        };
        writer.row(&[origin, destination]);
        Ok(())
    }
}

#[test]
fn successful_indexes_select_publication_for_both_native_graph_operators() {
    for (kind, expected) in [
        (OperatorName::Closure, [[42, 1]]),
        (OperatorName::Follow, [[1, 1]]),
    ] {
        let calls = Arc::new(AtomicUsize::default());
        let unary = unary_binding::factory::new(
            Off,
            crate::kernel_fixture::symbols(Off),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            Alternate(Arc::clone(&calls), Some(42_u64.into())),
            capture_dictionary::factory::new(Off, capture_walk::factory::new(Off)),
            occurrence_sink::factory::new(Off),
        );
        let NodeTable::Materialized(rows) = unary_binding::service_test::run(kind, unary).unwrap()
        else {
            panic!("selected graph publication must return a row")
        };
        assert_eq!(rows.rows_as_words(), expected);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}

#[test]
fn successful_custom_index_ignores_previous_adjacency_and_cached_rows() {
    let mut scratch = GraphScratch::default();
    let shape = test_dispatch::numeric_shape(2);
    let prior = TestTable::from_rows(&shape, &[&[42, 51], &[51, 64]]);
    let reader = prior.reader();
    let worker = graph_reads::worker();
    let indexed = graph_reads::index(&worker, &reader, &mut scratch)
        .index_graph(
            Endpoints {
                start: &"0".to_owned().into(),
                end: &"1".to_owned().into(),
            },
            &[],
            &shape,
            Destinations::Reachable,
        )
        .unwrap();
    let mut previous = Vec::new();
    graph_reads::walk(&worker, &mut scratch, &indexed, |word| {
        previous.push(u64::from(word));
    })
    .reachable_from(&[], 42_u64.into())
    .unwrap();
    assert_eq!(previous, [51, 64]);

    let binding = Alternate(Arc::new(AtomicUsize::default()), Some(42_u64.into()));
    let next_shape = test_operations::schema();
    let next = TestTable::from_rows(&next_shape, &[&[0, 42, 69, 0, 0, 0, 0, 0, 0, 0]]);
    let source = next.reader();
    let columns = graph_reads::index(&binding, &source, &mut scratch)
        .index_graph(
            Endpoints {
                start: &"parent".to_owned().into(),
                end: &"child".to_owned().into(),
            },
            &[],
            &next_shape,
            Destinations::Reachable,
        )
        .unwrap();
    let mut writer = TestWriter::new(&shape);
    graph_reads::publish(&binding, &mut scratch, &columns, &mut writer)
        .write_graph(Destinations::Reachable)
        .unwrap();
    assert_eq!(writer.finish().rows_as_words(), [[42, 69]]);
    let drivers = TestTable::from_rows(&shape, &[&[42, 0], &[51, 0]]);
    let driver = drivers.reader();
    let mut store = Store::<false>::default();
    let out = store.write(&shape, 2.into());
    let terms = [0_u32, 1].map(|col| Scalar::Column(1.into(), col.into(), Number));
    let rows = crate::kernels::concepts::seeded_projection::service_test::open(
        &projection::new(Off),
        &driver,
        &binding,
        &columns,
        &mut scratch,
        &mut store,
        out,
    )
    .project_seed(&SeedProjection {
        key: 0_u32.into(),
        residual: None,
        terms: &terms,
    })
    .unwrap();
    assert_eq!(rows.rows_as_words(), [[42, 69]]);
}

#[test]
fn selected_index_and_edge_loans_control_native_dispatch() {
    for kind in [
        OperatorName::Closure,
        OperatorName::Follow,
        OperatorName::Cycles,
    ] {
        let calls = Arc::new(AtomicUsize::default());
        let unary = unary_binding::factory::new(
            Off,
            crate::kernel_fixture::symbols(Off),
            crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
            Alternate(Arc::clone(&calls), None),
            capture_dictionary::factory::new(Off, capture_walk::factory::new(Off)),
            occurrence_sink::factory::new(Off),
        );
        let result = unary_binding::service_test::run(kind, unary);
        if kind == OperatorName::Cycles {
            let NodeTable::Materialized(rows) = result.expect("the selected edges form a cycle")
            else {
                panic!("cycle members must be published")
            };
            assert_eq!(rows.rows_as_words(), [[2, 2], [3, 3]]);
        } else {
            assert_eq!(
                result.err(),
                Some(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                    name: "selected-index".to_owned().into(),
                    shape: test_operations::schema()
                })))
            );
        }
        assert_eq!(calls.load(Ordering::Relaxed), 1, "{kind:?}");
    }
}

#[test]
fn index_and_walk_share_open_columns_but_cycles_keep_input_order() {
    let recorder = Recorder::default();
    let reads = Recorder::default();
    check(&super::factory::new(
        ScanRecorder {
            scope: "graph index",
            events: recorder.clone(),
        },
        crate::kernels::concepts::graph_read_binding::factory::new(ScanRecorder {
            scope: "physical reads",
            events: reads.clone(),
        }),
    ));
    let snapshot = recorder.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let physical = reads.snapshot().unwrap();
    let reader_points = &physical.threads[&std::thread::current().id()].points;
    let read = "ryo_operators::kernels::concepts::graph_read_binding::service::read";
    // Both index and component loans open the physical reader on failure and recovery.
    assert_eq!(reader_points[read].calls, 4);
    assert!(!reader_points.contains_key("graph.index.observer"));
    assert!(!points.contains_key(read));
    assert_eq!(points["graph.index.observer"].calls, 1);
    for (name, calls) in [
        ("operators.kernel.closure.adjacency", 2),
        (
            "ryo_operators::kernels::concepts::graph_index_binding::service::reset_search",
            1,
        ),
        (
            "ryo_operators::kernels::concepts::graph_index_binding::service::write_graph",
            4,
        ),
        (
            "ryo_operators::kernels::concepts::graph_index_binding::service::component_edges",
            2,
        ),
    ] {
        assert_eq!(points[name].calls, calls, "{name}");
    }
}

fn check<W>(worker: &W)
where
    W: GraphIndexBindingServicePort<Kit = ScanRecorder>,
{
    assert_eq!(worker.observer().scope, "graph index");
    let shape = worker
        .observer()
        .measure("graph.index.observer".into(), || {
            test_dispatch::numeric_shape(2)
        });
    let source = TestTable::from_rows(&shape, &[&[3, 7], &[1, 3], &[3, 7]]);
    let table = source.reader();
    let endpoints = Endpoints {
        start: &"0".to_owned().into(),
        end: &"1".to_owned().into(),
    };
    let missing = Endpoints {
        start: endpoints.start,
        end: &"absent".to_owned().into(),
    };
    let absent = || {
        GraphFault::Table(TableError::NoSuchColumn {
            name: "absent".to_owned().into(),
            shape: shape.clone(),
        })
    };
    let mut scratch = GraphScratch::default();
    let invalid_index = W::Index::from((worker, &table, &mut scratch));
    assert_eq!(
        invalid_index
            .index_graph(missing, &[], &shape, Destinations::Reachable)
            .err(),
        Some(absent())
    );
    let index = W::Index::from((worker, &table, &mut scratch));
    let columns = index
        .index_graph(endpoints, &[], &shape, Destinations::Reachable)
        .unwrap();
    assert_eq!(u64::from(columns.destination.at(0.into())), 7);
    assert_eq!(u64::from(columns.destination.at(1.into())), 3);

    let mut values = Vec::new();
    let wrong_width = [0_u64.into()];
    let unpartitioned = [];
    let origin = 1_u64.into();
    let initial = W::Walk::from((worker, &columns, &mut scratch, |word: CellWord| {
        values.push(u64::from(word));
    }));
    assert_eq!(initial.reachable_from(&unpartitioned, origin), Ok(()));
    assert_eq!(values, [3, 7]);

    values.clear();
    let rejected_walk = W::Walk::from((worker, &columns, &mut scratch, |word: CellWord| {
        values.push(u64::from(word));
    }));
    assert_eq!(
        rejected_walk.reachable_from(&wrong_width, origin),
        Err(GraphFault::ShapeMismatch)
    );
    assert_eq!(values.len(), 0);
    let walk = W::Walk::from((worker, &columns, &mut scratch, |word: CellWord| {
        values.push(u64::from(word));
    }));
    assert_eq!(walk.reachable_from(&unpartitioned, origin), Ok(()));
    assert_eq!(values, [3, 7]);

    check_publication(worker, &columns, &mut scratch, &shape);
    let invalid_edges = W::Edges::from((worker, &table));
    assert_eq!(
        invalid_edges.component_edges(missing, &shape).err(),
        Some(absent())
    );
    let edges = W::Edges::from((worker, &table));
    assert_eq!(
        edges
            .component_edges(endpoints, &shape)
            .unwrap()
            .collect::<Vec<_>>(),
        [(3_u64, 7_u64), (1, 3), (3, 7)]
            .map(|(from, to)| DirectedEdge::from((CellWord::from(from), CellWord::from(to))))
    );
}

fn check_publication<W, C>(
    worker: &W,
    columns: &GraphColumns<C, W::State>,
    scratch: &mut GraphScratch,
    shape: &Shape,
) where
    W: GraphIndexBindingServicePort,
    C: ColumnReadServicePort,
{
    let expected = [[3_u64, 7], [1, 3], [1, 7]];
    let mut output = TestWriter::new(shape);
    let first = W::Publish::from((worker, columns, &mut *scratch, &mut output));
    assert_eq!(first.write_graph(Destinations::Reachable), Ok(()));
    assert_eq!(output.finish().rows_as_words(), expected);

    // The origin slots remain indexed while their backing adjacency is unavailable.
    let outgoing = std::mem::take(&mut scratch.edges.outgoing);
    let mut rejected = TestWriter::new(shape);
    let damaged = W::Publish::from((worker, columns, &mut *scratch, &mut rejected));
    assert_eq!(
        damaged.write_graph(Destinations::Reachable),
        Err(GraphFault::ShapeMismatch)
    );
    assert_eq!(rejected.finish().rows_as_words().len(), 0);
    scratch.edges.outgoing = outgoing;

    let mut recovered = TestWriter::new(shape);
    let publisher = W::Publish::from((worker, columns, &mut *scratch, &mut recovered));
    assert_eq!(publisher.write_graph(Destinations::Reachable), Ok(()));
    assert_eq!(recovered.finish().rows_as_words(), expected);

    // This table has reachable destinations but no self-edges.
    let mut fixed_points = TestWriter::new(shape);
    let fixed = W::Publish::from((worker, columns, scratch, &mut fixed_points));
    assert_eq!(fixed.write_graph(Destinations::Fixed), Ok(()));
    assert_eq!(fixed_points.finish().rows_as_words().len(), 0);
}

#[test]
fn emits_partition_values_in_declared_order_before_the_endpoints() {
    let endpoints = [Number; 2];
    let mut writer = TestWriter::new(&test_dispatch::numeric_shape(4));
    writer.emit_partitioned(
        [31.into(), 17.into()].into_iter(),
        &[Number; 2],
        endpoints,
        5.into(),
        11.into(),
    );
    assert_eq!(writer.finish().rows_as_words(), [[31, 17, 5, 11]]);

    let mut unpartitioned = TestWriter::new(&test_dispatch::numeric_shape(2));
    unpartitioned.emit_partitioned([].into_iter(), &[], endpoints, 5.into(), 11.into());
    assert_eq!(unpartitioned.finish().rows_as_words(), [[5, 11]]);
}

#[derive(Default)]
struct ProjectedEdge {
    kinds: Vec<CellKind>,
    words: Vec<u64>,
}
impl RowWriteServicePort for ProjectedEdge {
    fn row(&mut self, _: &[CellWord]) {
        panic!("partitioned edges require projection");
    }
    fn project_row(
        &mut self,
        row: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    ) {
        assert_eq!(row.kinds.len(), 4);
        assert_eq!(row.values.len(), 4);
        self.kinds.extend(row.kinds);
        self.words.extend(row.values.map(u64::from));
    }
    fn gather(
        &mut self,
        _: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        _: RowCount,
    ) {
        panic!("unexpected column gather");
    }
    fn append(
        &mut self,
        _: impl ExactSizeIterator<Item = impl Iterator<Item = CellWord>>,
        _: RowCount,
    ) {
        panic!("unexpected column append");
    }
}

#[test]
fn partition_width_controls_kind_fallback_and_truncation() {
    for (supplied, expected) in [
        (&[File][..], [File, Symbol, Node, Symbol]),
        (&[File, Number, Flag][..], [File, Number, Flag, Symbol]),
        (
            &[File, Number, Flag, Span, Node][..],
            [File, Number, Flag, Span],
        ),
    ] {
        let mut edge = ProjectedEdge::default();
        edge.emit_partitioned(
            [31.into(), 17.into()].into_iter(),
            supplied,
            [Node, Symbol],
            5.into(),
            11.into(),
        );
        assert_eq!(edge.kinds, expected);
        assert_eq!(edge.words, [31, 17, 5, 11]);
    }
}
