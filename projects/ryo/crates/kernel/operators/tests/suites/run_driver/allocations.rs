//! Measure recursive evaluation after file reset and memo reuse within that file.
use crate::span_budget::SpanBudget;
use crate::{producer, run_factory};
use dhat::{HeapStats, Profiler};
use ryo_operators::run::types::NodeTable;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;

#[test]
fn memo_hit_allocates_nothing() {
    if !crate::isolated(concat!(module_path!(), "::memo_hit_allocates_nothing")) {
        return;
    }
    let _session = Profiler::builder().testing().build();
    let blocks = [256, 4096].map(|rows| {
        let kit = SpanBudget::new("operators.run", || HeapStats::get().total_blocks);
        let mut work = producer::new(kit.clone(), rows, true);
        drop(run_factory::execute(&mut work).unwrap());
        assert!(
            kit.last(2) > 0,
            "cold recursive evaluation allocates output"
        );
        work.worker.ended();
        let before = HeapStats::get();
        assert!(matches!(
            run_factory::execute(&mut work).unwrap(),
            NodeTable::Materialized(_)
        ));
        let warm = kit.last(4);
        let published = HeapStats::get();
        assert!(matches!(
            run_factory::execute(&mut work).unwrap(),
            NodeTable::Materialized(_)
        ));
        assert_eq!(kit.last(5), 0);
        assert_eq!(HeapStats::get().curr_bytes, published.curr_bytes);
        work.worker.ended();
        let after = HeapStats::get();
        assert_eq!(after.curr_bytes, before.curr_bytes);
        assert_eq!(after.total_blocks - before.total_blocks, 2);
        warm
    });
    assert_eq!(blocks, [2, 2]);
}
