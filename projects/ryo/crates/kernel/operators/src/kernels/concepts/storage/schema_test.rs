//! Observe each indexed endpoint read, the stored edges, and the actual emitted component rows.
use super::schema::{Components, DirectedEdge, GraphFault, Vertex};
use crate::kernels::concepts::columns::schema::OpenedColumns;
use crate::kernels::concepts::graph_index_binding::interface::ComponentEdgesServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::kernels::concepts::graph_read_binding::interface_test as graph_reads;
use crate::kernels::concepts::partitions::schema::PartitionProbe;
use crate::kernels::concepts::partitions::schema::Partitions;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::test_tables::{TestTable, TestWriter};
use crate::{
    cases, operator_catalog::errors::NoColumnNamedFault, operator_catalog::errors::OperatorFault,
};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, DirectSlice, RowNumber, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::cell::Cell;

const ORIGINAL: &str = "crates/ryo/crates/derived/src/domain/cycle_adjacency/service_test.rs";

#[derive(Clone, Copy)]
struct Counted<'a> {
    words: &'a [u64],
    reads: &'a Cell<usize>,
}
impl ColumnRead for Counted<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.reads.set(self.reads.get() + 1);
        self.words
            .get(usize::try_from(u32::from(row)).expect("input row fits"))
            .expect("input ordinal")
            .to_owned()
            .into()
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}
fn endpoints() -> Shape {
    ["from", "to"]
        .map(|name| ShapeColumn {
            name: name.to_owned().into(),
            kind: CellKind::Number,
        })
        .to_vec()
        .into()
}
#[test]
fn domain_cycle_adjacency_service_test_succeeds() {
    let mut graph = Components::default();
    for (label, from, to, wanted_edges, wanted_rows) in [
        (
            "a_two_node_loop_leaves_each_node_for_the_other",
            vec![1, 2],
            vec![2, 1],
            vec![1, 0],
            vec![vec![1, 1], vec![2, 2]],
        ),
        (
            "duplicate_edges_stay_duplicate",
            vec![1, 1],
            vec![2, 2],
            vec![1, 1],
            vec![],
        ),
        (
            "a_thousand_edges_are_each_read_once",
            vec![7; 1000],
            vec![7; 1000],
            vec![0; 1000],
            vec![vec![7, 7]],
        ),
    ] {
        let from_reads = Cell::new(0);
        let to_reads = Cell::new(0);
        let from_words = Counted {
            words: &from,
            reads: &from_reads,
        };
        let to_words = Counted {
            words: &to,
            reads: &to_reads,
        };
        let mut writer = TestWriter::new(&endpoints());
        writer
            .emit_components(
                &mut graph,
                (0..u32::try_from(from.len()).unwrap()).map(|row| DirectedEdge {
                    origin: Vertex(from_words.at(row.into())),
                    successor: Vertex(to_words.at(row.into())),
                }),
            )
            .unwrap();
        let stored = graph
            .forward
            .iter()
            .take(graph.nodes.len())
            .flatten()
            .map(|slot| slot.0)
            .collect::<Vec<_>>();
        cases::check(
            ORIGINAL,
            label,
            &(wanted_edges, from.len(), to.len(), wanted_rows),
            &(
                stored,
                from_reads.get(),
                to_reads.get(),
                writer.finish().rows_as_words(),
            ),
        );
    }
}
#[test]
fn domain_cycle_adjacency_service_test_refuses() {
    let shape = endpoints();
    let edges = TestTable::from_rows(&shape, &[&[1, 2]]);
    let mut writer = TestWriter::new(&shape);
    let source_name = "from".to_owned().into();
    let dest_name = "missing".to_owned().into();
    let result = graph_reads::edges(&graph_reads::worker(), &edges.reader())
        .component_edges(
            Endpoints {
                start: &source_name,
                end: &dest_name,
            },
            &shape,
        )
        .and_then(|edges| writer.emit_components(&mut GraphScratch::default().components, edges))
        .map_err(OperatorFault::from);
    cases::check(
        ORIGINAL,
        "a_destination_column_the_rows_lack_is_refused",
        &Err(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: "missing".to_owned().into(),
            shape,
        }))),
        &result,
    );
    assert_eq!(writer.finish().rows_as_words(), Vec::<Vec<u64>>::new());
}

/// Build the actual component index for a two-column relation and retain its emitted cycle rows.
fn indexed(edges: &[&[u64]]) -> (Components, Vec<Vec<u64>>) {
    let shape = endpoints();
    let table = TestTable::from_rows(&shape, edges);
    let reader = table.reader();
    let mut graph = Components::default();
    let mut writer = TestWriter::new(&shape);
    writer
        .emit_components(
            &mut graph,
            graph_reads::edges(&graph_reads::worker(), &reader)
                .component_edges(
                    Endpoints {
                        start: &"from".to_owned().into(),
                        end: &"to".to_owned().into(),
                    },
                    &shape,
                )
                .unwrap(),
        )
        .expect("valid endpoint columns");
    (graph, writer.finish().rows_as_words())
}

#[test]
fn domain_adjacency_types_compact_graph_value_test_succeeds() {
    const ORIGIN: &str =
        "crates/ryo/crates/derived/src/domain/adjacency/types/compact_graph/value_test.rs";
    let (graph, cycles) = indexed(&[&[1, 2], &[2, 3]]);
    assert_eq!(
        cycles,
        Vec::<Vec<u64>>::new(),
        "acyclic edges produce no cycle rows"
    );
    let slot = |word| {
        graph
            .slots
            .get(&Vertex(CellWord::from(word)))
            .map(|slot| slot.0)
    };
    cases::check(
        ORIGIN,
        "a_value_has_the_vertex_of_its_first_sighting",
        &Some(1),
        &slot(2_u64),
    );
    cases::check(
        ORIGIN,
        "a_value_never_seen_has_no_vertex",
        &None,
        &slot(9_u64),
    );
    let shape = endpoints();
    let table = TestTable::from_rows(&shape, &[&[1, 2], &[2, 3]]);
    let reader = table.reader();
    let mut opened = OpenedColumns::default();
    let keys = reader.bind_columns(&mut opened, &[]);
    let partition =
        Option::<RowNumber>::from(PartitionProbe(&Partitions::default(), keys.as_ref(), &[]))
            .map(u32::from);
    cases::check(
        ORIGIN,
        "the_empty_key_is_the_first_partition",
        &Some(0),
        &partition,
    );
    // The current graph owns one edge list per vertex. Read every boundary, including the end
    // after the terminal vertex, to compare its covered edge ranges with the original CSR.
    let mut boundaries = vec![0];
    let mut total = 0;
    for edges in graph
        .forward
        .get(..graph.nodes.len())
        .expect("one active list per vertex")
    {
        total += edges.len();
        boundaries.push(total);
    }
    cases::check(
        ORIGIN,
        "offsets_cover_every_vertex_and_one_more",
        &[0, 1, 2, 2].as_slice(),
        &boundaries.as_slice(),
    );
}

#[test]
fn domain_adjacency_types_forest_parents_value_test_succeeds() {
    const ORIGIN: &str =
        "crates/ryo/crates/derived/src/domain/adjacency/types/forest_parents/value_test.rs";
    let (graph, cycles) = indexed(&[&[1, 0]]);
    assert_eq!(
        cycles,
        Vec::<Vec<u64>>::new(),
        "acyclic edges produce no cycle rows"
    );
    let parents = |word| {
        let slot = graph
            .slots
            .get(&Vertex(CellWord::from(word)))
            .expect("original vertex")
            .0;
        graph
            .reverse
            .get(slot)
            .expect("incoming edges")
            .iter()
            .map(|parent| u64::from(graph.nodes.get(parent.0).expect("known parent").0))
            .collect::<Vec<_>>()
    };
    cases::check(ORIGIN, "a_child_has_its_parent", &vec![1], &parents(0_u64));
    cases::check(ORIGIN, "a_root_has_no_parent", &vec![], &parents(1_u64));
}

const ADJACENCY: &str = "crates/ryo/crates/derived/src/domain/adjacency/service_test.rs";

#[test]
fn domain_adjacency_service_test_succeeds() {
    let (chain, cycles) = indexed(&[&[1, 2], &[2, 3]]);
    let nodes = chain
        .nodes
        .iter()
        .map(|node| u64::from(node.0))
        .collect::<Vec<_>>();
    cases::check(
        ADJACENCY,
        "a_chain_of_two_edges_has_three_vertices",
        &vec![1, 2, 3],
        &nodes,
    );
    // Check the original chain's unique incoming edge at each non-root node as well as
    // the actual worker's cycle result. A cycle has one incoming edge per node too.
    let parent_counts = chain
        .reverse
        .iter()
        .take(chain.nodes.len())
        .map(Vec::len)
        .collect::<Vec<_>>();
    cases::check(
        ADJACENCY,
        "a_chain_has_a_validated_forest",
        &(vec![0, 1, 1], Vec::<Vec<u64>>::new()),
        &(parent_counts, cycles),
    );
    let (_, cyclic_rows) = indexed(&[&[1, 2], &[2, 1]]);
    cases::check(
        ADJACENCY,
        "a_loop_has_no_forest",
        &vec![vec![1, 1], vec![2, 2]],
        &cyclic_rows,
    );
}

#[test]
fn domain_adjacency_service_test_refuses() {
    let shape = endpoints();
    let table = TestTable::from_rows(&shape, &[&[1, 2]]);
    let start = ColumnName::from("from".to_owned());
    let missing = ColumnName::from("missing-endpoint".to_owned());
    let reader = table.reader();
    let fault = graph_reads::index(
        &graph_reads::worker(),
        &reader,
        &mut GraphScratch::default(),
    )
    .index_graph(
        Endpoints {
            start: &start,
            end: &missing,
        },
        &[],
        &shape,
        Destinations::Reachable,
    );
    let actual = match fault {
        Err(GraphFault::Table(TableError::NoSuchColumn { name, .. })) => Some(name),
        _ => None,
    };
    cases::check(
        ADJACENCY,
        "an_endpoint_column_the_rows_lack_is_refused",
        &Some(missing),
        &actual,
    );
}
