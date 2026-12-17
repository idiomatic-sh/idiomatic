//! Exercise driver values, both endpoints, residual filtering and a refused partition.
use super::interface::SeededProjectionServicePort;
use crate::compare::types::Scalar;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_read_binding::{
    factory as bindings, interface_test as graph_reads,
};
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::seeded_projection_binding::interface::SeededProjectionBindingServicePort;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::concepts::select_execution::schema::SeedProjection;
use crate::operator_catalog::errors::OperatorFault;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use instrumentation::recording::Recorder;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

#[test]
fn only_reachable_residuals_preserve_the_driving_value() {
    let shape = test_dispatch::numeric_shape(3);
    let kit = Recorder::default();
    let searches = Recorder::default();
    let selected = crate::kernels::concepts::graph_index_binding::factory::new(
        searches.clone(),
        bindings::new(searches.clone()),
    );
    let edges = TestTable::from_rows(&shape, &[&[1, 3, 7], &[3, 5, 7]]);
    let edge = edges.reader();
    let drivers = TestTable::from_rows(&shape, &[&[1, 5, 91], &[1, 4, 92], &[u64::MAX, 5, 93]]);
    let driver = drivers.reader();
    let mut graph = GraphScratch::default();
    let mut partitioned = GraphScratch::default();
    let start = "0".to_owned().into();
    let end = "1".to_owned().into();
    let endpoints = || Endpoints {
        start: &start,
        end: &end,
    };
    let columns = graph_reads::index(&graph_reads::worker(), &edge, &mut graph)
        .index_graph(endpoints(), &[], &shape, Destinations::Reachable)
        .unwrap();
    let keyed = graph_reads::index(&graph_reads::worker(), &edge, &mut partitioned)
        .index_graph(
            endpoints(),
            &["2".to_owned().into()],
            &shape,
            Destinations::Reachable,
        )
        .unwrap();
    let mut store = Store::<false>::default();
    let mut refused = Store::<false>::default();
    let output = store.write(&shape, 1.into());
    let other = refused.write(&shape, 1.into());
    check(
        open(
            &crate::kernels::concepts::seeded_projection::factory::new(kit.clone()),
            &driver,
            &selected,
            &columns,
            &mut graph,
            &mut store,
            output,
        ),
        open(
            &crate::kernels::concepts::seeded_projection::factory::new(kit.clone()),
            &driver,
            &graph_reads::worker(),
            &keyed,
            &mut partitioned,
            &mut refused,
            other,
        ),
    );
    let observed = searches.snapshot().expect("the selected walk completed");
    let reset = &observed.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::graph_index_binding::service::reset_search"];
    assert_eq!(reset.calls, 1, "two drivers share one cached origin");
    let snapshot = kit.snapshot().expect("all projections completed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::seeded_projection::service::project_seed"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["Succeeded"], 1);
    assert_eq!(point.outcomes["Failed"], 1);
}

fn check(
    service: impl SeededProjectionServicePort<Table = TestTable>,
    refused: impl SeededProjectionServicePort<Table = TestTable>,
) {
    let terms = [(0, 2_u32), (1, 0), (1, 1)]
        .map(|(source, col)| Scalar::Column(source.into(), col.into(), CellKind::Number));
    let projection = SeedProjection {
        key: 0_u32.into(),
        residual: Some(1_u32.into()),
        terms: &terms,
    };
    assert_eq!(
        service.project_seed(&projection),
        Ok(TestTable::from_rows(
            &test_dispatch::numeric_shape(3),
            &[&[91, 1, 5]]
        ))
    );
    assert_eq!(
        refused.project_seed(&projection),
        Err(OperatorFault::ShapeMismatch)
    );
}

/// Exercise the same selected session constructor as the kernel worker.
pub(crate) fn open<'a, D, G, C, S, T>(
    policy: &'a T,
    driver: &'a D,
    graph: &'a G,
    columns: &'a GraphColumns<C, G::State>,
    scratch: &'a mut GraphScratch,
    store: &'a mut S,
    writer: S::Writer,
) -> T::Session<'a, D, G, C, S>
where
    T: SeededProjectionBindingServicePort,
    D: TableColumnsServicePort + 'a,
    G: GraphIndexBindingServicePort + 'a,
    C: ColumnReadServicePort + 'a,
    S: Tables + 'a,
{
    T::Session::from((policy, driver, graph, columns, scratch, store, writer))
}
