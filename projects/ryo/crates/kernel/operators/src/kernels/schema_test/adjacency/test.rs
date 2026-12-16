//! Compare the archived adjacency obligations with the graph that the live worker actually indexes.
#![cfg(test)]
use crate::cases;
use crate::kernels::concepts::graph_index::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::partitions::schema::PartitionProbe;
use crate::kernels::concepts::storage::schema::{GraphFault, PartitionedVertex, Vertex};
use crate::kernels::concepts::traversal::service as traversal;
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch, Search};
use crate::test_tables::TestTable;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::RowNumber;
use ryo_table::table::types::{CellKind, CellWord, ColumnName, RowHit, ShapeColumn};

const ORIGINAL: &str = "crates/ryo/crates/derived/src/domain/closure_adjacency/service_test.rs";

#[test]
fn domain_closure_adjacency_service_test_succeeds() {
    let [from, to, partition] =
        ["from", "to", "partition"].map(|value| ColumnName::from(value.to_owned()));
    let shape = Shape::from(
        [&from, &to, &partition]
            .map(|name| ShapeColumn {
                name: name.clone(),
                kind: CellKind::Number,
            })
            .to_vec(),
    );
    let edges = TestTable::from_rows(&shape, &[&[1, 2, 0], &[1, 3, 0], &[2, 3, 1]]);
    let mut graph = GraphScratch::default();
    let ends = Endpoints {
        start: &from,
        end: &to,
    };
    let _complete = edges
        .reader()
        .index_graph(&mut graph, ends, &[], &shape, Destinations::Reachable)
        .expect("complete graph");
    cases::check(
        ORIGINAL,
        "the_sources_are_distinct",
        &2,
        &traversal::scratch_edges(&graph).starts.len(),
    );
    let capacity = traversal::scratch_edges(&graph).starts.capacity();
    let key_reader = edges.reader();
    let bound = key_reader
        .index_graph(
            &mut graph,
            ends,
            std::slice::from_ref(&partition),
            &shape,
            Destinations::Reachable,
        )
        .expect("two partitions");
    let isolated = Option::<RowNumber>::from(PartitionProbe(
        &traversal::scratch_edges(&graph).groups,
        bound.keys.as_ref(),
        &[1.into()],
    ))
    .expect("second partition");
    let actual = traversal::scratch_edges(&graph)
        .starts
        .iter()
        .filter(|(key, _)| key.0 == isolated)
        .flat_map(|(_, slot)| {
            traversal::scratch_edges(&graph)
                .outgoing
                .get(slot.0)
                .into_iter()
                .flatten()
        })
        .map(|row| u32::from(*row))
        .collect::<Vec<_>>();
    cases::check(
        ORIGINAL,
        "positions_select_the_edges_of_the_partition",
        &vec![2],
        &actual,
    );
    let short = TestTable::from_rows(&shape, &[&[1, 2, 0]]);
    let _short = short
        .reader()
        .index_graph(&mut graph, ends, &[], &shape, Destinations::Reachable)
        .expect("same worker rewritten");
    cases::check(
        ORIGINAL,
        "a_recycled_partition_keeps_the_capacity_it_grew",
        &(1, true),
        &(
            traversal::scratch_edges(&graph).starts.len(),
            traversal::scratch_edges(&graph).starts.capacity() >= capacity,
        ),
    );
}
#[test]
fn domain_closure_adjacency_service_test_refuses() {
    let absent = ColumnName::from("missing".to_owned());
    let start = ColumnName::from("start".to_owned());
    let shape = Shape::from(vec![ShapeColumn {
        name: start.clone(),
        kind: CellKind::Number,
    }]);
    let table = TestTable::from_rows(&shape, &[&[1]]);
    let reader = table.reader();
    let fault = reader.index_graph(
        &mut GraphScratch::default(),
        Endpoints {
            start: &absent,
            end: &start,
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
        ORIGINAL,
        "a_source_column_the_rows_lack_is_refused",
        &Some(absent),
        &actual,
    );
}

const MEMBERSHIP: &str = "crates/ryo/crates/derived/src/domain/membership/service_test.rs";
const PARTITIONS: &str = "crates/ryo/crates/derived/src/domain/partition/service_test.rs";

/// The source key, destination word and partition are deliberately three different columns.
fn populations() -> (Shape, [ColumnName; 3]) {
    let columns = ["source", "word", "partition"].map(|name| ColumnName::from(name.to_owned()));
    let shape = Shape::from(
        columns
            .iter()
            .map(|name| ShapeColumn {
                name: name.clone(),
                kind: CellKind::Number,
            })
            .collect::<Vec<_>>(),
    );
    (shape, columns)
}

#[test]
fn domain_membership_service_test_succeeds() {
    let (shape, [start, end, _]) = populations();
    let rows = TestTable::from_rows(&shape, &[&[0, 3, 0], &[0, 3, 0], &[0, 7, 0]]);
    let source = rows.reader();
    let mut graph = GraphScratch::default();
    let column = source
        .index_graph(
            &mut graph,
            Endpoints {
                start: &start,
                end: &end,
            },
            &[],
            &shape,
            Destinations::Reachable,
        )
        .expect("original word column");
    let mut reached = Vec::new();
    crate::kernels::concepts::traversal::service::reachable_from(
        &mut graph,
        &column,
        &[],
        0.into(),
        |word| {
            reached.push(u64::from(word));
        },
    )
    .expect("original origin");
    reached.sort_unstable();
    cases::check(
        MEMBERSHIP,
        "repeated_values_are_one_member",
        &vec![3, 7],
        &reached,
    );
    let marks = [3_u64, 4, 7].map(|word| {
        traversal::scratch_walk(&graph)
            .visited
            .contains(&Vertex(word.into()))
    });
    cases::check(
        MEMBERSHIP,
        "dense_marks_follow_the_vertex_list",
        &[true, false, true],
        &marks,
    );
}

#[test]
fn domain_membership_service_test_refuses() {
    let (shape, [start, _, _]) = populations();
    let rows = TestTable::from_rows(&shape, &[&[0, 3, 0]]);
    let missing = ColumnName::from("missing-word".to_owned());
    let reader = rows.reader();
    let fault = reader.index_graph(
        &mut GraphScratch::default(),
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
        MEMBERSHIP,
        "a_column_the_rows_lack_is_refused",
        &Some(missing),
        &actual,
    );
}

#[test]
fn domain_partition_service_test_succeeds() {
    let (shape, [start, end, partition]) = populations();
    for (case, keys, queried, expected) in [
        (
            "a_clustered_stream_keeps_its_original_order",
            [1, 1, 2],
            [1_u64, 2],
            [0, 1, 2],
        ),
        (
            "returning_key_runs_sort_by_hash_then_row",
            [1, 2, 1],
            [2, 1],
            [1, 0, 2],
        ),
    ] {
        let rows = keys.map(|value| [0, 7, value]);
        let input = TestTable::from_rows(&shape, &rows.each_ref().map(<[u64; 3]>::as_slice));
        let reader = input.reader();
        let mut adjacency = GraphScratch::default();
        let bound = reader
            .index_graph(
                &mut adjacency,
                Endpoints {
                    start: &start,
                    end: &end,
                },
                std::slice::from_ref(&partition),
                &shape,
                Destinations::Reachable,
            )
            .expect("actual partition column");
        // The worker queries partitions on demand. Query them in the order in the archived
        // outcome and observe the original physical row positions returned from each bucket.
        let mut physical = Vec::new();
        for key in queried {
            let group = Option::<RowNumber>::from(PartitionProbe(
                &traversal::scratch_edges(&adjacency).groups,
                bound.keys.as_ref(),
                &[CellWord::from(key)],
            ))
            .expect("present partition");
            let slot = traversal::scratch_edges(&adjacency)
                .starts
                .get(&PartitionedVertex(group, Vertex(0.into())))
                .expect("partitioned origin");
            physical.extend(
                traversal::scratch_edges(&adjacency)
                    .outgoing
                    .get(slot.0)
                    .expect("outgoing positions")
                    .iter()
                    .copied()
                    .map(u32::from),
            );
        }
        cases::check(PARTITIONS, case, &expected.as_slice(), &physical.as_slice());
    }
}

#[test]
fn domain_partition_service_test_refuses() {
    let (shape, [start, end, _]) = populations();
    let rows = TestTable::from_rows(&shape, &[&[0, 3, 1]]);
    let missing = ColumnName::from("missing-partition".to_owned());
    let reader = rows.reader();
    let fault = reader.index_graph(
        &mut GraphScratch::default(),
        Endpoints {
            start: &start,
            end: &end,
        },
        std::slice::from_ref(&missing),
        &shape,
        Destinations::Reachable,
    );
    let actual = match fault {
        Err(GraphFault::Table(TableError::NoSuchColumn { name, .. })) => Some(name),
        _ => None,
    };
    cases::check(
        PARTITIONS,
        "a_key_column_the_rows_lack_is_refused",
        &Some(missing),
        &actual,
    );
}

/// The original worker starts a file without any memberships, frontier or staged results.
#[test]
fn domain_physical_plan_types_walk_scratch_value_test_succeeds() {
    let worker = GraphScratch::default();
    let empty = traversal::scratch_walk(&worker).visited.is_empty()
        && traversal::scratch_walk(&worker).touched.is_empty()
        && traversal::scratch_walk(&worker).stack.is_empty()
        && traversal::scratch_walk(&worker).found.is_empty()
        && traversal::scratch_edges(&worker).starts.is_empty()
        && traversal::scratch_edges(&worker).outgoing.is_empty()
        && traversal::scratch_edges(&worker).fixed.is_empty()
        && traversal::scratch_edges(&worker)
            .partition_columns
            .is_empty();
    cases::check(
        "crates/ryo/crates/operators/src/domain/physical_plan/types/walk_scratch/value_test.rs",
        "a_new_walk_scratch_holds_nothing",
        &true,
        &empty,
    );
}

/// Charge exactly the original 1,000 three-entity resets after retaining room for 100,000.
#[test]
fn domain_physical_plan_types_visited_set_value_test_succeeds() {
    const ORIGINAL_SET: &str =
        "crates/ryo/crates/operators/src/domain/physical_plan/types/visited_set/value_test.rs";
    let mut search = Search::default();
    let word = |n: u64| Vertex(n.into());
    let _first = traversal::meet(&mut search, word(7));
    cases::check(
        ORIGINAL_SET,
        "an_entity_met_again_in_one_walk_is_in_the_set",
        &RowHit::Hit,
        &traversal::meet(&mut search, word(7)),
    );
    let _small = traversal::reset_search(&mut search);
    for n in 0..100_000 {
        let _new_vertex = traversal::meet(&mut search, word(n));
    }
    let capacity = search.visited.capacity();
    let _huge = traversal::reset_search(&mut search);
    cases::check(
        ORIGINAL_SET,
        "an_entity_met_before_a_reset_is_out_after_it",
        &RowHit::Miss,
        &traversal::meet(&mut search, word(0)),
    );
    let _single = traversal::reset_search(&mut search);
    let mut processed = 0;
    for walk in 0..1_000 {
        for n in walk * 3..(walk + 1) * 3 {
            assert_eq!(
                traversal::meet(&mut search, word(n)),
                RowHit::Miss,
                "old memberships must be gone"
            );
        }
        processed += usize::from(traversal::reset_search(&mut search));
    }
    cases::check(
        ORIGINAL_SET,
        "small_walks_after_a_huge_walk_reset_at_the_cost_of_what_they_met",
        &(3_000, capacity),
        &(processed, search.visited.capacity()),
    );
}
