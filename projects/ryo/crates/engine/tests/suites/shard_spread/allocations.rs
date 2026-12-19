//! A worker returning no answers requires no extra allocation for serial dispatch.
use crate::fake_store::Store;
use dhat::HeapStats;
use instrumentation::Off;
use ryo_engine::shard_spread::{
    factory,
    interface::{DispatchServicePort as _, ShardSpreadServicePort},
    types::{CrossFileJobs, JobAnswers},
};
use ryo_table::table::types::Count;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let dispatch = factory::new::<Store>(Off);
    let _profiler = crate::profile("spread/dispatch");
    let before = HeapStats::get();
    exercise(&dispatch);
    let after = HeapStats::get();
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}
fn exercise<S>(service: &S)
where
    S: ShardSpreadServicePort<Store>,
{
    for count in 1_usize..=1024_usize {
        let jobs = CrossFileJobs {
            group_count: Count::from(1_usize),
            registered_work: Count::from(count),
        };
        let session = S::Session::from((service, |_, _| Ok(JobAnswers::default())));
        assert_eq!(std::hint::black_box(session.spread(jobs)).err(), None);
    }
}
