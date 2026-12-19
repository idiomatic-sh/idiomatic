//! Verify graph traversal kernels execute on worker buffers.
use super::interface::{TraversalServicePort, TraversalSessionServicePort as _};
use crate::cases;
use crate::kernels::concepts::graph_index_binding::interface::ComponentEdgesServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_index_binding::interface::SeededWalkServicePort as _;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::kernels::concepts::graph_read_binding::factory as bindings;
use crate::kernels::concepts::graph_read_binding::interface_test as graph_reads;
use crate::kernels::concepts::storage::schema::{Components, DirectedEdge, Vertex};
use crate::kernels::schema::{Destinations, Endpoints, GraphScratch};
use crate::kernels::types_test;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::service_test::Calls;
use crate::run::types::TableHandle;
use crate::test_tables::{TestTable, TestWriter};
use crate::{
    operator_catalog::types::OperatorName, run::types::NodeTable, test_operations, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::CellWord;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::cell::OnceCell;
use std::ops::Index;

#[test]
fn runs_traversal_kernels_end_to_end() {
    for (name, expected) in [
        (OperatorName::Axis, vec![1, 3]),
        (OperatorName::SubtreeClass, vec![0, 0, 0, 0]),
        (OperatorName::OrderedDfs, vec![0, 1, 0, 1]),
        (OperatorName::Worklist, vec![0, 0, 0, 0]),
    ] {
        let kit = Recorder::default();
        let mut work =
            test_operations::workload(name, 4, kit.clone()).expect("traversal workload builds");
        let NodeTable::Materialized(output) =
            test_worker::execute(&mut work).expect("traversal executes")
        else {
            panic!("missing {name:?} traversal rows");
        };
        let actual = output
            .rows_as_words()
            .iter()
            .map(|row| *row.last().expect("traversal field"))
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{name:?}");
        let snapshot = kit.snapshot().expect("closed kernel spans");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        let point = "ryo_operators::kernels::concepts::traversal::service::ordered_dfs";
        if name == OperatorName::OrderedDfs {
            assert_eq!(points[point].calls, 1);
            assert_eq!(points[point].outcomes["Succeeded"], 1);
        } else {
            assert!(!points.contains_key(point));
        }
    }
}

#[test]
fn malformed_graph_reports_a_shape_mismatch() {
    assert_eq!(
        OperatorFault::from(crate::kernels::concepts::storage::schema::GraphFault::ShapeMismatch),
        OperatorFault::ShapeMismatch
    );
}

#[test]
fn borrowed_edges_preserve_direction_and_publish_only_cyclic_vertices() {
    let shape = crate::test_dispatch::numeric_shape(2);
    let table = TestTable::from_rows(&shape, &[&[7, 3], &[3, 7], &[7, 9], &[1, 1]]);
    let reader = table.reader();
    let endpoints = Endpoints {
        start: &"0".to_owned().into(),
        end: &"1".to_owned().into(),
    };
    let worker = graph_reads::worker();
    let mut edges = graph_reads::edges(&worker, &reader)
        .component_edges(endpoints, &shape)
        .unwrap()
        .peekable();
    assert_eq!(
        edges.peek(),
        Some(&DirectedEdge {
            origin: Vertex(7.into()),
            successor: Vertex(3.into())
        })
    );
    let mut scratch = Components::default();
    let mut writer = TestWriter::new(&shape);
    writer.emit_components(&mut scratch, edges).unwrap();
    assert_eq!(writer.finish().rows_as_words(), [[1, 1], [3, 3], [7, 7]]);
    let mut reused = TestWriter::new(&shape);
    reused
        .emit_components(&mut scratch, std::iter::empty())
        .unwrap();
    assert_eq!(reused.finish().rows_as_words(), Vec::<Vec<u64>>::new());
}

#[test]
fn publishes_from_the_bound_physical_readers() {
    let recorder = Recorder::default();
    check(&super::factory::new(recorder.clone()));
    let snapshot = recorder.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::traversal::service::ordered_dfs"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.outcomes["Succeeded"], 1);
}

fn check<V>(policy: &V)
where
    V: TraversalServicePort<Policy = Recorder>,
{
    let ordered = "ryo_operators::kernels::concepts::traversal::service::ordered_dfs";
    assert_eq!(policy.walk_policy(), &Calls(ordered, 0));
    let physical = crate::run_factory::execution(Off, crate::kernel_fixture::symbols(Off));
    let mut work = test_operations::workload(OperatorName::OrderedDfs, 4, Off).unwrap();
    let tables = work.input.tables.clone();
    let roots = tables[0].reader();
    let edges = tables[1].reader();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = types_test::prepared_frame(&mut work, &slots);
    let node = Index::index(frame.program.as_ref(), frame.node);
    let missing = V::Session::from((policy.walk_policy(), &physical, &mut frame, None, [None; 3]));
    assert_eq!(missing.traverse(node), Err(OperatorFault::MissingInput));
    assert!(matches!(frame.output, NodeTable::Absent));
    assert_eq!(policy.walk_policy(), &Calls(ordered, 0));
    let walk = V::Session::from((
        policy.walk_policy(),
        &physical,
        &mut frame,
        Some(&roots),
        [Some(edges), None, None],
    ));
    assert_eq!(walk.traverse(node), Ok(()));
    let NodeTable::Materialized(TableHandle::Owned(output)) = frame.output else {
        panic!("ordered traversal did not publish")
    };
    assert_eq!(last_words(&output), [0, 1, 0, 1]);
    assert_eq!(policy.walk_policy(), &Calls(ordered, 1));
    check_other_kinds(policy);
    assert_eq!(policy.walk_policy(), &Calls(ordered, 1));
}

fn last_words(table: &TestTable) -> Vec<u64> {
    table
        .rows_as_words()
        .iter()
        .map(|row| *row.last().unwrap())
        .collect()
}

fn check_other_kinds<V>(policy: &V)
where
    V: TraversalServicePort,
{
    let physical = crate::run_factory::execution(Off, crate::kernel_fixture::symbols(Off));
    for (kind, expected) in [
        (OperatorName::SubtreeClass, vec![0, 0, 0, 0]),
        (OperatorName::Worklist, vec![0, 0, 0, 0]),
        (OperatorName::AsOf, vec![]),
    ] {
        let mut work = test_operations::workload(kind, 4, Off).unwrap();
        let tables = work.input.tables.clone();
        let primary = tables[0].reader();
        let extras = if kind == OperatorName::Worklist {
            [
                Some(tables[1].reader()),
                Some(tables[2].reader()),
                Some(tables[0].reader()),
            ]
        } else {
            [1, 2, 3].map(|n| tables.get(n).map(|table| table.reader()))
        };
        let slots = [const { OnceCell::new() }; 2];
        let mut frame = types_test::prepared_frame(&mut work, &slots);
        let node = Index::index(frame.program.as_ref(), frame.node);
        if kind != OperatorName::AsOf {
            let missing =
                V::Session::from((policy.walk_policy(), &physical, &mut frame, None, [None; 3]));
            assert_eq!(missing.traverse(node), Err(OperatorFault::MissingInput));
            assert!(matches!(frame.output, NodeTable::Absent));
        }
        let session = V::Session::from((
            policy.walk_policy(),
            &physical,
            &mut frame,
            Some(&primary),
            extras,
        ));
        if kind == OperatorName::AsOf {
            assert_eq!(session.traverse(node), Err(OperatorFault::WrongBinding));
            assert!(matches!(frame.output, NodeTable::Absent));
            continue;
        }
        assert_eq!(session.traverse(node), Ok(()));
        let NodeTable::Materialized(TableHandle::Owned(output)) = frame.output else {
            panic!("missing traversal output")
        };
        assert_eq!(last_words(&output), expected, "{kind:?}");
    }
}

/// Charge exactly the original 1,000 three-entity resets after retaining room for 100,000.
#[test]
fn domain_physical_plan_types_visited_set_value_test_succeeds() {
    const ORIGINAL_SET: &str =
        "crates/ryo/crates/operators/src/domain/physical_plan/types/visited_set/value_test.rs";
    let shape = crate::test_dispatch::numeric_shape(2);
    let mut rows = TestWriter::new(&shape);
    // Distinct origins force fresh walks. All destinations are leaves.
    for _ in 0_u8..2 {
        rows.row(&[100_000.into(), 7.into()]);
    }
    for n in 0_u64..100_000 {
        rows.row(&[100_001.into(), n.into()]);
    }
    rows.row(&[100_002.into(), 0.into()]);
    for n in 0_u64..3_000 {
        rows.row(&[(100_003 + n / 3).into(), n.into()]);
    }
    // The next uncached walk resets the final triple.
    rows.row(&[101_003.into(), 7.into()]);
    let edges = rows.finish();
    let reader = edges.reader();
    let mut graph = GraphScratch::default();
    let columns = graph_reads::index(&graph_reads::worker(), &reader, &mut graph)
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
    let kit = Recorder::default();
    let worker = crate::kernels::concepts::graph_index_binding::factory::new(
        kit.clone(),
        bindings::new(kit.clone()),
    );
    let walk = |scratch: &mut GraphScratch, origin: u64| {
        let mut found = Vec::new();
        graph_reads::walk(&worker, scratch, &columns, |word: CellWord| {
            found.push(u64::from(word));
        })
        .reachable_from(&[], origin.into())
        .unwrap();
        found
    };
    let costs = || {
        let snapshot = kit.snapshot().unwrap();
        let reset = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::graph_index_binding::service::reset_search"];
        (reset.calls, reset.counts["previous_slots"])
    };
    cases::check(
        ORIGINAL_SET,
        "an_entity_met_again_in_one_walk_is_in_the_set",
        &vec![7],
        &walk(&mut graph, 100_000),
    );
    let first = costs();
    assert_eq!(walk(&mut graph, 100_000), [7]);
    assert_eq!(walk(&mut graph, 101_004), Vec::<u64>::new());
    assert_eq!(costs(), first, "cached and absent origins skip the reset");
    assert_eq!(walk(&mut graph, 100_001).len(), 100_000);
    let capacity = graph.walk.visited.capacity();
    cases::check(
        ORIGINAL_SET,
        "an_entity_met_before_a_reset_is_out_after_it",
        &vec![0],
        &walk(&mut graph, 100_002),
    );
    assert_eq!(walk(&mut graph, 100_003), [0, 1, 2]);
    // Each uncached walk clears the preceding origin's memberships.
    let (before, slots) = costs();
    for index in 1_u64..1_000 {
        let n = index * 3;
        assert_eq!(walk(&mut graph, 100_003 + index), [n, n + 1, n + 2]);
    }
    assert_eq!(walk(&mut graph, 101_003), [7]);
    let (after, processed) = costs();
    assert_eq!(after - before, 1_000);
    cases::check(
        ORIGINAL_SET,
        "small_walks_after_a_huge_walk_reset_at_the_cost_of_what_they_met",
        &(3_000, capacity),
        &(processed - slots, graph.walk.visited.capacity()),
    );
}
