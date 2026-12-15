//! The active kernel returns the projected rows and accounts for all input rows.
use crate::{builder, suites::producer};
use instrumentation::recording::Recorder;
use ryo_operators::run::types::NodeTable;

#[test]
fn projection_returns_first_occurrences_and_counts() {
    let kit = Recorder::default();
    let mut work = producer::projection(kit.clone(), 8, false);
    let NodeTable::Materialized(table) = builder::execute(&mut work).unwrap() else {
        panic!("expected a materialized projection")
    };
    assert!(table.names().eq(["key"]));
    assert_eq!(table.rows_as_words(), [vec![7], vec![4], vec![6]]);
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points["ryo_operators::active_kernel::service::kernel"].calls,
        1
    );
    let counts = &points["operators.kernel.project"].counts;
    assert_eq!(counts["rows_in"], 8);
    assert_eq!(counts["rows_out"], 3);
}
