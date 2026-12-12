//! Verify graph traversal kernels execute on worker buffers.
use crate::test_operations::workload;
use crate::test_worker::execute;
use crate::{NodeTable, OperatorName};

#[test]
fn runs_traversal_kernels_end_to_end() {
    for (name, expected) in [
        (OperatorName::Axis, vec![1, 3]),
        (OperatorName::SubtreeClass, vec![0, 0, 0, 0]),
        (OperatorName::OrderedDfs, vec![0, 1, 0, 1]),
        (OperatorName::Worklist, vec![0, 0, 0, 0]),
    ] {
        let kit = instrumentation::recording::Recorder::default();
        let mut work = workload(name, 4, kit.clone()).expect("traversal workload builds");
        let NodeTable::Materialized(output) = execute(&mut work).expect("traversal executes")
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
        super::service::graph_fault(
            crate::kernels::concepts::storage::schema::GraphFault::ShapeMismatch
        ),
        crate::OperatorFault::ShapeMismatch
    );
}
