//! The worker binds the codec and the prefix reader to the caller's recorder.
use instrumentation::recording::Recorder;
use ryo_operators::{
    prefix::interface::PrefixServicePort as _,
    prepare::concepts::snapshot::interface::SnapshotServicePort as _,
    worker::interface::WorkerServicePort as _,
};
use ryo_tree::tree_read::{interface::TreeReadServicePort as _, types::Presence};

#[test]
fn restored_kind_selection_is_visible_to_the_other_worker_branch() {
    let kit = Recorder::default();
    let tree = crate::builder::empty_tree();
    let (_, _, plan, _) = crate::syntax::kind_filter();
    let codec = crate::builder::worker(kit.clone(), tree.lookup().clone()).snapshots();
    let prefix = crate::builder::worker(kit.clone(), tree.lookup().clone()).prefix();
    let saved = codec.snapshot_prepared(&plan);
    assert_eq!(saved.nodes.len(), 2);
    assert_eq!(saved.prefix.matchers.len(), 1);
    let restored = codec
        .restore_prepared(saved)
        .expect("valid captured kind filter");
    assert_eq!(prefix.has_matchers(&restored), Presence::Present);
    assert_eq!(usize::from(prefix.compiled_matcher_count(&restored)), 1);
    assert_eq!(
        prefix.has_matchers(&ryo_operators::prepare::types::PreparedProgram::default()),
        Presence::Absent
    );
    let recorded = kit.snapshot().expect("worker recording");
    let points = &recorded.threads[&std::thread::current().id()].points;
    for name in [
        "ryo_operators::worker::service::snapshots",
        "ryo_operators::worker::service::prefix",
        "ryo_operators::prepare::concepts::snapshot::service::snapshot_prepared",
        "ryo_operators::prepare::concepts::snapshot::service::restore_prepared",
    ] {
        assert_eq!(points[name].calls, 1, "{name}");
    }
}
