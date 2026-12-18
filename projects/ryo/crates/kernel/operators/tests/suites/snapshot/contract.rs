//! Persistent plans keep the original node ordering and reject invalid pool references.
use instrumentation::Off;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::snapshot::interface::SnapshotServicePort as _;
use ryo_operators::snapshot::types::{CallPoolId, PreparedRestoreFault};
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort as _;

#[test]
fn restored_nodes_keep_their_calls_and_reject_unknown_call_ids() {
    let tree = crate::run_factory::empty_tree();
    let codec = crate::run_factory::worker(Off, tree.lookup().clone()).snapshots();
    let (_, _, plan, _) = crate::syntax::kind_filter();
    let mut saved = codec.snapshot_prepared(&plan);
    let restored = codec
        .restore_prepared(saved.clone())
        .expect("valid captured prefix");
    for id in [0_u32, 1] {
        let source = PreparedNode::from((&plan, id.into()));
        let copy = PreparedNode::from((&restored, id.into()));
        assert_eq!(copy.call, source.call);
        assert_eq!(copy.shape, source.shape);
        assert_eq!(copy.inputs, source.inputs);
    }
    saved.nodes.first_mut().expect("root node").call_id = CallPoolId(u32::MAX);
    assert!(matches!(
        codec.restore_prepared(saved),
        Err(PreparedRestoreFault::InvalidPoolIndex)
    ));
}
