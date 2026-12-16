//! Check edge order and reuse through the selected reader.
use super::interface::GraphIndexServicePort;
use crate::kernels::concepts::component_edges::interface::ComponentEdgesServicePort;
use crate::kernels::concepts::graph_read_binding::interface::GraphReadBindingServicePort;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table_columns::interface::TableColumnsServicePort;

struct Worker;
impl ObservationServicePort for Worker {
    type Kit = Off;
    fn operation_observer(&self) -> &Off {
        &Off
    }
}

pub(crate) fn index<'a, 'r, T>(
    source: &'r T,
    scratch: &'a mut GraphScratch,
) -> impl GraphIndexServicePort<Cursor = T::Cursor<'r>> + 'a
where
    'r: 'a,
    T: TableColumnsServicePort,
{
    <Worker as GraphReadBindingServicePort>::Index::from((&Worker, source, scratch))
}

pub(crate) fn edges<T>(source: &T) -> impl ComponentEdgesServicePort
where
    T: TableColumnsServicePort,
{
    <Worker as GraphReadBindingServicePort>::Edges::from((&Worker, source))
}

#[test]
fn reuses_adjacency_storage_across_sources_and_preserves_edge_order() {
    let shape = test_dispatch::numeric_shape(2);
    let table = TestTable::from_rows(&shape, &[&[2, 5], &[1, 2], &[2, 9]]);
    let reader = table.reader();
    let mut graph = GraphScratch::default();
    let endpoints = Endpoints {
        start: &"0".to_owned().into(),
        end: &"1".to_owned().into(),
    };
    let indexed = index(&reader, &mut graph)
        .index_graph(endpoints, &[], &shape, Destinations::Reachable)
        .unwrap();
    assert_eq!(graph.edges.outgoing[0], [0.into(), 2.into()]);
    assert_eq!(u64::from(indexed.destination.at(2.into())), 9);

    let second = TestTable::from_rows(&shape, &[&[6, 8]]);
    let second_reader = second.reader();
    let next = index(&second_reader, &mut graph)
        .index_graph(endpoints, &[], &shape, Destinations::Reachable)
        .unwrap();
    assert_eq!(graph.edges.start_order.len(), 1);
    assert_eq!(graph.edges.outgoing[0], [0.into()]);
    assert_eq!(u64::from(next.destination.at(0.into())), 8);
    assert_eq!(u64::from(indexed.destination.at(2.into())), 9);
}
