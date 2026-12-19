//! Warm projection scratch must stay bounded as repeated input grows.
use crate::span_budget::SpanBudget;
use crate::{producer, run_factory};
use dhat::{HeapStats, Profiler};
use ryo_operators::run::types::NodeTable;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;

#[test]
fn warm_projection_budget() {
    if !crate::isolated(concat!(module_path!(), "::warm_projection_budget")) {
        return;
    }
    let _session = Profiler::builder().testing().build();
    let blocks = [256, 4096].map(|rows| {
        let kit = SpanBudget::new("ryo_operators::active_kernel::service::kernel", || {
            HeapStats::get().total_blocks
        });
        let mut work = producer::new(kit.clone(), rows, false);
        drop(run_factory::execute(&mut work).unwrap());
        work.worker.ended();
        let before = HeapStats::get();
        assert!(matches!(
            run_factory::execute(&mut work).unwrap(),
            NodeTable::Materialized(_)
        ));
        work.worker.ended();
        let after = HeapStats::get();
        assert_eq!(after.curr_bytes, before.curr_bytes);
        assert_eq!(after.total_blocks - before.total_blocks, 1);
        kit.last(2)
    });
    assert_eq!(blocks, [1, 1]);
}
