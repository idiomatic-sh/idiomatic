//! Warm projection scratch must stay bounded as repeated input grows.
use crate::builder;
use crate::suites::{SpanBudget, producer};
use dhat::Profiler;
use ryo_operators::run::types::NodeTable;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;

#[test]
fn warm_projection_budget() {
    if !crate::isolated(concat!(module_path!(), "::warm_projection_budget")) {
        return;
    }
    let _session = Profiler::builder().testing().build();
    let blocks = [256, 4096].map(|rows| {
        let kit = SpanBudget::new("ryo_operators::active_kernel::service::kernel");
        let mut work = producer::projection(kit.clone(), rows, false);
        drop(builder::execute(&mut work).unwrap());
        work.worker.ended();
        assert!(matches!(
            builder::execute(&mut work).unwrap(),
            NodeTable::Materialized(_)
        ));
        kit.last(2)
    });
    assert_eq!(blocks, [1, 1]);
}
