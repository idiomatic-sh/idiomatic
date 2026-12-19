//! Each round trip releases its owned snapshot pools and restored graph.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::snapshot::interface::SnapshotServicePort as _;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use std::hint;

#[test]
fn repeated_round_trips_retain_no_storage() {
    if !crate::isolated(concat!(
        module_path!(),
        "::repeated_round_trips_retain_no_storage"
    )) {
        return;
    }
    let _profiler = Profiler::builder().testing().build();
    let tree = crate::run_factory::empty_tree();
    let codec = crate::run_factory::worker(Off, tree.lookup().clone()).snapshots();
    let (_, _, plan, _) = crate::syntax::kind_filter();
    let round_trip = || {
        let saved = codec.snapshot_prepared(hint::black_box(&plan));
        assert_eq!(saved.nodes.len(), 2);
        let restored = codec
            .restore_prepared(saved)
            .expect("valid captured prefix");
        drop(hint::black_box(restored));
    };
    round_trip();
    let before = HeapStats::get();
    for _ in 0_usize..8 {
        round_trip();
    }
    let after = HeapStats::get();
    assert!(after.total_blocks > before.total_blocks);
    assert_eq!(after.curr_blocks, before.curr_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
