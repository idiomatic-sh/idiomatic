//! Construct each worker graph without allocating heap storage.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_operators::prefix::interface::PrefixServicePort as _;
use ryo_operators::prepare::concepts::snapshot::interface::SnapshotServicePort as _;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use ryo_tree::tree_read::types::Presence;
use std::hint;

#[test]
fn selecting_either_graph_allocates_no_blocks() {
    if !crate::isolated(concat!(
        module_path!(),
        "::selecting_either_graph_allocates_no_blocks"
    )) {
        return;
    }
    let _profiler = Profiler::builder().testing().build();
    let tree = crate::builder::empty_tree();
    let (_, _, plan, _) = crate::syntax::kind_filter();
    let before = HeapStats::get();
    let codec = hint::black_box(
        crate::builder::worker(Off, hint::black_box(tree.lookup().clone())).snapshots(),
    );
    let prefix = hint::black_box(
        crate::builder::worker(Off, hint::black_box(tree.lookup().clone())).prefix(),
    );
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    let restored = codec
        .restore_prepared(codec.snapshot_prepared(&plan))
        .expect("valid two-node graph");
    assert_eq!(prefix.has_matchers(&restored), Presence::Present);
    assert_eq!(usize::from(prefix.compiled_matcher_count(&restored)), 1);
}
