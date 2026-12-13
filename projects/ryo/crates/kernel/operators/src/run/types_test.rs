//! Step counts distinguish a new worker materialization from a repeat in another file.

use crate::run::interface::{WorkerFactory, WorkerFrame as _, WorkerMemo, WorkerResults as _};
use crate::test_tables::Store;

#[test]
fn per_file_counters_retain_the_workers_prior_made_marks() {
    let mut worker = WorkerFactory::open(
        &Store::<false>::default(),
        ryo_table::WorkerShare(1_usize.into()),
    );
    for ordinal in [5, 5] {
        WorkerMemo::counted(&mut worker, ordinal.into());
    }
    let first = worker.counts();
    assert_eq!(
        (u64::from(first.nodes_made), u64::from(first.step_runs)),
        (1, 2)
    );
    worker.ended();
    WorkerMemo::counted(&mut worker, 5.into());
    WorkerMemo::counted(&mut worker, 1.into());
    let second = worker.counts();
    assert_eq!(
        (u64::from(second.nodes_made), u64::from(second.step_runs)),
        (1, 2)
    );
}
