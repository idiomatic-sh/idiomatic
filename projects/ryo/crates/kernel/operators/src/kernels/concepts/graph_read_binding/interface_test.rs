//! Check edge order and reuse through the selected reader.
use super::factory;
use super::interface::{GraphReadBindingServicePort, GraphReaderServicePort as _};
use super::types::{GraphBuffers, GraphRequest};
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexBindingServicePort;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};

use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::test_dispatch;
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::CellWord;
use ryo_table::table_columns::interface::TableColumnsServicePort;

pub(crate) fn index<'a, 'r, G, T>(
    binding: &'a G,
    source: &'r T,
    scratch: &'a mut GraphScratch,
) -> G::Index<'a, 'r, T>
where
    'r: 'a,
    G: GraphIndexBindingServicePort,
    T: TableColumnsServicePort,
{
    G::Index::from((binding, source, scratch))
}

pub(crate) fn worker() -> impl GraphIndexBindingServicePort<State = ()> {
    crate::kernels::concepts::graph_index_binding::factory::new(Off, factory::new(Off))
}

pub(crate) fn walk<'a, G, C, F>(
    binding: &'a G,
    scratch: &'a mut GraphScratch,
    columns: &'a GraphColumns<C, G::State>,
    emit: F,
) -> G::Walk<'a, C, F>
where
    G: GraphIndexBindingServicePort,
    C: ColumnReadServicePort,
    F: FnMut(CellWord),
{
    G::Walk::from((binding, columns, scratch, emit))
}

pub(crate) fn publish<'a, G, C, W>(
    binding: &'a G,
    scratch: &'a mut GraphScratch,
    columns: &'a GraphColumns<C, G::State>,
    writer: &'a mut W,
) -> G::Publish<'a, C, W>
where
    G: GraphIndexBindingServicePort,
    C: ColumnReadServicePort,
    W: RowWriteServicePort,
{
    G::Publish::from((binding, columns, scratch, writer))
}

pub(crate) fn edges<'a, G, T>(binding: &'a G, source: &'a T) -> G::Edges<'a, T>
where
    G: GraphIndexBindingServicePort,
    T: TableColumnsServicePort,
{
    G::Edges::from((binding, source))
}

#[test]
fn reuses_adjacency_storage_across_sources_and_preserves_edge_order() {
    let graph_worker = worker();
    let shape = test_dispatch::numeric_shape(2);
    let table = TestTable::from_rows(&shape, &[&[2, 5], &[1, 2], &[2, 9]]);
    let reader = table.reader();
    let mut graph = GraphScratch::default();
    let endpoints = Endpoints {
        start: &"0".to_owned().into(),
        end: &"1".to_owned().into(),
    };
    let indexed = index(&graph_worker, &reader, &mut graph)
        .index_graph(endpoints, &[], &shape, Destinations::Reachable)
        .unwrap();
    assert_eq!(graph.edges.outgoing[0], [0.into(), 2.into()]);
    assert_eq!(u64::from(indexed.destination.at(2.into())), 9);

    let second = TestTable::from_rows(&shape, &[&[6, 8]]);
    let second_reader = second.reader();
    let next = index(&graph_worker, &second_reader, &mut graph)
        .index_graph(endpoints, &[], &shape, Destinations::Reachable)
        .unwrap();
    assert_eq!(graph.edges.start_order.len(), 1);
    assert_eq!(graph.edges.outgoing[0], [0.into()]);
    assert_eq!(u64::from(next.destination.at(0.into())), 8);
    assert_eq!(u64::from(indexed.destination.at(2.into())), 9);
}

#[test]
fn partition_cursors_follow_requested_order_including_repeated_keys() {
    check(&factory::new(Off));
}

fn check<G>(binding: &G)
where
    G: GraphReadBindingServicePort,
{
    let shape = test_dispatch::numeric_shape(3);
    let table = TestTable::from_rows(&shape, &[&[13, 27, 42]]);
    let reader = table.reader();
    let mut positions = Vec::new();
    let mut kinds = Vec::new();
    let opened = G::Reader::from((
        binding,
        &reader,
        GraphBuffers::Index {
            positions: &mut positions,
            kinds: &mut kinds,
        },
    ))
    .read(GraphRequest {
        shape: &shape,
        start: &"0".to_owned().into(),
        end: &"1".to_owned().into(),
        partitions: &[
            "2".to_owned().into(),
            "0".to_owned().into(),
            "2".to_owned().into(),
        ],
    })
    .unwrap();
    assert_eq!(
        opened
            .keys
            .as_ref()
            .iter()
            .map(|column| u64::from(column.at(0.into())))
            .collect::<Vec<_>>(),
        [42, 13, 42]
    );
    assert_eq!(u64::from(opened.origin.at(0.into())), 13);
    assert_eq!(u64::from(opened.destination.at(0.into())), 27);
}
