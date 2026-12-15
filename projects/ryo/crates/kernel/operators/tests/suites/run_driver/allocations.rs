//! A memoized request must avoid allocating another producer frame or table.
use crate::builder;
use crate::suites::{SpanBudget, producer};
use dhat::Profiler;
use ryo_operators::run::types::NodeTable;

#[test]
fn memo_hit_allocates_nothing() {
    if !crate::isolated(concat!(module_path!(), "::memo_hit_allocates_nothing")) {
        return;
    }
    let _session = Profiler::builder().testing().build();
    let kit = SpanBudget::new("operators.run");
    let mut work = producer::projection(kit.clone(), 4096, true);
    drop(builder::execute(&mut work).unwrap());
    assert!(
        kit.last(2) > 0,
        "cold recursive evaluation allocates output"
    );
    assert!(matches!(
        builder::execute(&mut work).unwrap(),
        NodeTable::Materialized(_)
    ));
    assert_eq!(kit.last(3), 0);
}
