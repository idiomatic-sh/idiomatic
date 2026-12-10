//! Step counts distinguish a new worker materialization from a repeat in another file.
use super::service;
use crate::test_tables::Store;

#[test]
fn per_file_counters_retain_the_workers_prior_made_marks() {
    let mut worker = service::worker(Store::<false>::default());
    for ordinal in [5, 5] {
        service::counted(&mut worker, ordinal.into());
    }
    let first = service::counts(&worker);
    assert_eq!(
        (u64::from(first.nodes_made), u64::from(first.step_runs)),
        (1, 2)
    );
    service::ended(&mut worker);
    service::counted(&mut worker, 5.into());
    service::counted(&mut worker, 1.into());
    let second = service::counts(&worker);
    assert_eq!(
        (u64::from(second.nodes_made), u64::from(second.step_runs)),
        (1, 2)
    );
}
