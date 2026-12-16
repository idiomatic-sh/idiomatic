//! Verify graph loans through the worker selected at the public composition point.
use super::interface::{
    ComponentEdgesServicePort, GraphIndexBindingServicePort, GraphIndexServicePort,
    SeededWalkServicePort,
};
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::storage::schema::{DirectedEdge, GraphFault};
use crate::kernels::concepts::unary_binding;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use crate::operator_catalog::types::OperatorName;
use crate::run::types::NodeTable;
use crate::test_operations;
use crate::test_tables::TestTable;
use instrumentation::Off;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellWord, ColumnName};
use ryo_table::table_columns::interface::TableColumnsServicePort;
use std::marker::PhantomData;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Clone)]
struct Alternate(Arc<AtomicUsize>);

impl GraphIndexBindingServicePort for Alternate {
    type Index<'a, 'r: 'a, T: TableColumnsServicePort + 'r> = RefusedIndex<'a, T::Cursor<'r>>;
    type Edges<'a, T: TableColumnsServicePort + 'a> = Cycle<'a>;
    type Walk<'a, C: ColumnReadServicePort + 'a, F: FnMut(CellWord)> = MissingIndex;
}

struct RefusedIndex<'a, C>(&'a AtomicUsize, PhantomData<C>);
impl<'a, 'r: 'a, T: TableColumnsServicePort + 'r> From<(&'a Alternate, &'r T, &'a mut GraphScratch)>
    for RefusedIndex<'a, T::Cursor<'r>>
{
    fn from((binding, _, _): (&'a Alternate, &'r T, &'a mut GraphScratch)) -> Self {
        Self(&binding.0, PhantomData)
    }
}
impl<C: ColumnReadServicePort> GraphIndexServicePort for RefusedIndex<'_, C> {
    type Cursor = C;
    fn index_graph(
        self,
        endpoints: Endpoints<'_>,
        partitions: &[ColumnName],
        shape: &Shape,
        _: Destinations,
    ) -> Result<GraphColumns<C>, GraphFault> {
        assert_eq!(self.0.fetch_add(1, Ordering::Relaxed), 0);
        assert_eq!(endpoints.start.as_ref(), "parent");
        assert_eq!(endpoints.end.as_ref(), "child");
        assert_eq!(partitions, []);
        Err(GraphFault::Table(TableError::NoSuchColumn {
            name: "selected-index".to_owned().into(),
            shape: shape.clone(),
        }))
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
struct MissingIndex;
impl<'a, C, F> From<(&'a Alternate, &'a GraphColumns<C>, &'a mut GraphScratch, F)>
    for MissingIndex
{
    fn from(_: (&'a Alternate, &'a GraphColumns<C>, &'a mut GraphScratch, F)) -> Self {
        Self
    }
}
impl SeededWalkServicePort for MissingIndex {
    fn reachable_from(self, _: &[CellWord], _: CellWord) -> Result<(), GraphFault> {
        Err(GraphFault::ShapeMismatch)
    }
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
            ryo_symbols::factory::new(Off),
            crate::run::concepts::row_groups::factory::new(Off),
            Alternate(Arc::clone(&calls)),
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
    check(&super::factory::new(
        crate::kernels::concepts::graph_read_binding::factory::new(Off),
    ));
}

fn check<W>(worker: &W)
where
    W: GraphIndexBindingServicePort,
{
    let shape = crate::test_dispatch::numeric_shape(2);
    let source = TestTable::from_rows(&shape, &[&[3, 7], &[1, 3], &[3, 7]]);
    let table = source.reader();
    let endpoints = Endpoints {
        start: &"0".to_owned().into(),
        end: &"1".to_owned().into(),
    };
    let mut scratch = GraphScratch::default();
    let columns = W::Index::from((worker, &table, &mut scratch))
        .index_graph(endpoints, &[], &shape, Destinations::Reachable)
        .unwrap();
    assert_eq!(u64::from(columns.destination.at(0.into())), 7);
    let mut values = Vec::new();
    W::Walk::from((worker, &columns, &mut scratch, |word: CellWord| {
        values.push(u64::from(word));
    }))
    .reachable_from(&[], 1_u64.into())
    .unwrap();
    assert_eq!(values, [3, 7]);
    assert_eq!(
        W::Edges::from((worker, &table))
            .component_edges(endpoints, &shape)
            .unwrap()
            .collect::<Vec<_>>(),
        [(3_u64, 7_u64), (1, 3), (3, 7)]
            .map(|(from, to)| DirectedEdge::from((CellWord::from(from), CellWord::from(to))))
    );
}
