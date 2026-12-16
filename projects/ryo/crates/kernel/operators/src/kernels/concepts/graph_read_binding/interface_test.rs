//! Check edge order and reuse through the selected reader.
use super::service::GraphReadBindingService;
use crate::kernels::concepts::graph_index_binding::interface::ComponentEdgesServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort;
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::seeded_projection::interface::SeededWalkBindingServicePort;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};

use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::CellWord;
use ryo_table::table_columns::interface::TableColumnsServicePort;

static WORKER: GraphReadBindingService<Off> = GraphReadBindingService::new(Off);

pub(crate) fn index<'a, 'r, T>(
    source: &'r T,
    scratch: &'a mut GraphScratch,
) -> impl GraphIndexServicePort<Cursor = T::Cursor<'r>> + 'a
where
    'r: 'a,
    T: TableColumnsServicePort,
{
    <GraphReadBindingService<Off> as GraphIndexBindingServicePort>::Index::from((
        &WORKER, source, scratch,
    ))
}

pub(crate) fn seeds<'a, C>(
    scratch: &'a mut GraphScratch,
    columns: &'a GraphColumns<C>,
) -> impl SeededWalkBindingServicePort + 'a
where
    C: ColumnReadServicePort,
{
    <GraphReadBindingService<Off> as GraphIndexBindingServicePort>::Seeds::from((scratch, columns))
}

pub(crate) fn walk<W, F>(seeds: &mut W, emit: F) -> W::Walk<'_, F>
where
    W: SeededWalkBindingServicePort,
    F: FnMut(CellWord),
{
    W::Walk::from((seeds, emit))
}

pub(crate) fn edges<T>(source: &T) -> impl ComponentEdgesServicePort
where
    T: TableColumnsServicePort,
{
    <GraphReadBindingService<Off> as GraphIndexBindingServicePort>::Edges::from((&WORKER, source))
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
