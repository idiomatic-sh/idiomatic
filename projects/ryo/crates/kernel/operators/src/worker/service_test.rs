//! Exercise the public worker closures with an empty plan.
use super::interface::WorkerServicePort;
use crate::{PreparedProgram, SnapshotServicePort as _, prefix::interface::PrefixServicePort as _};
use instrumentation::Off;
use ryo_tree::tree_read::{interface::TreeReadServicePort as _, types::Presence};

#[test]
fn the_same_plan_round_trips_without_syntax() {
    let tree = crate::builder::empty_tree();
    check(
        crate::factory::new(Off, tree.lookup().clone()),
        crate::factory::new(Off, tree.lookup().clone()),
    );
}
fn check(codec: impl WorkerServicePort, worker: impl WorkerServicePort) {
    let snapshots = codec.snapshots();
    let prefix = worker.prefix();
    let empty = PreparedProgram::default();
    let saved = snapshots.snapshot_prepared(&empty);
    let restored = snapshots.restore_prepared(saved).expect("valid empty plan");
    assert_eq!(prefix.has_matchers(&restored), Presence::Absent);
}
