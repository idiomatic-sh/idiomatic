//! A second demand reads the memo without executing either producer again.
use crate::{builder, suites::producer};
use instrumentation::recording::Recorder;
use ryo_operators::run::types::NodeTable;

#[test]
fn recursive_demand_publishes_and_reuses_rows() {
    let kit = Recorder::default();
    let mut work = producer::projection(kit.clone(), 8, true);
    for calls in [2, 3] {
        let NodeTable::Materialized(table) = builder::execute(&mut work).unwrap() else {
            panic!("expected a materialized projection")
        };
        assert_eq!(table.rows_as_words(), [vec![7], vec![4], vec![6]]);
        let snapshot = kit.snapshot().unwrap();
        let points = &snapshot.threads[&std::thread::current().id()].points;
        assert_eq!(points["operators.run"].calls, calls);
        assert_eq!(points["operators.run"].counts["rows_out"], 3 * calls);
        assert_eq!(points["operators.kernel.project"].calls, 2);
    }
}
