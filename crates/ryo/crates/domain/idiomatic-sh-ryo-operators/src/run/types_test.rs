//! Step counts distinguish a new worker materialization from a repeat in another file.
use super::{schema, service};
use crate::test_tables::Store;

#[test]
fn per_file_counters_retain_the_workers_prior_made_marks() {
    let mut worker = schema::worker(Store::<false>::default());
    for ordinal in [5, 5] {
        schema::counted(&mut worker, ordinal.into());
    }
    let first = service::counts(&worker);
    assert_eq!(
        (u64::from(first.nodes_made), u64::from(first.step_runs)),
        (1, 2)
    );
    service::ended(&mut worker);
    schema::counted(&mut worker, 5.into());
    schema::counted(&mut worker, 1.into());
    let second = service::counts(&worker);
    assert_eq!(
        (u64::from(second.nodes_made), u64::from(second.step_runs)),
        (1, 2)
    );
}
