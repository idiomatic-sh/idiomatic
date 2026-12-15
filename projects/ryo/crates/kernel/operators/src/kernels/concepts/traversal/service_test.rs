//! Verify graph traversal kernels execute on worker buffers.
use crate::kernels::concepts::graph_index::interface::GraphIndexServicePort as _;
use crate::kernels::concepts::graph_output::interface::GraphOutputServicePort as _;
use crate::kernels::concepts::storage::schema::{Components, DirectedEdge, Vertex};
use crate::kernels::schema::Endpoints;
use crate::test_tables::{TestTable, TestWriter};
use crate::{
    operator_catalog::types::OperatorName, run::types::NodeTable, test_operations, test_worker,
};
use instrumentation::recording::Recorder;
use ryo_table::table_write::interface::TableWriteServicePort as _;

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
        crate::operator_catalog::errors::OperatorFault::from(
            crate::kernels::concepts::storage::schema::GraphFault::ShapeMismatch
        ),
        crate::operator_catalog::errors::OperatorFault::ShapeMismatch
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
    let mut edges = reader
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
