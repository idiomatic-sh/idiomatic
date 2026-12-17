//! Step counts distinguish a new worker materialization from a repeat in another file.
use crate::run::concepts::frame_accounting::interface::FrameAccountingServicePort as _;
use crate::test_tables::Store;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;

#[test]
fn per_file_counters_retain_the_workers_prior_made_marks() {
    let mut worker = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    let initial = worker.counts();
    assert_eq!(
        (u64::from(initial.nodes_made), u64::from(initial.step_runs)),
        (0, 0)
    );
    assert!(matches!(
        worker.rows(5.into()),
        crate::run::types::NodeRows::Absent
    ));
    for ordinal in [5, 5] {
        worker.count_run(ordinal.into());
    }
    let first = worker.counts();
    assert_eq!(
        (u64::from(first.nodes_made), u64::from(first.step_runs)),
        (1, 2)
    );
    worker.ended();
    worker.count_run(5.into());
    worker.count_run(1.into());
    let second = worker.counts();
    assert_eq!(
        (u64::from(second.nodes_made), u64::from(second.step_runs)),
        (1, 2)
    );
}
