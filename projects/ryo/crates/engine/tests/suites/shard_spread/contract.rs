//! Serial dispatch propagates the first worker error and closes both measurements.
use crate::fake_store::Store;
use crate::recorder::PointLog;
use ryo_engine::cross_file::errors::CrossFileError;
use ryo_engine::shard_spread::{
    factory,
    interface::{DispatchServicePort as _, ShardSpreadServicePort},
    types::{CrossFileJobs, JobAnswers},
};
use ryo_table::table::types::Count;

#[test]
fn public_contract() {
    let log = PointLog::default();
    let dispatch = factory::new::<Store>(log.clone());
    exercise(&dispatch);
    assert_eq!(log.pair("cross_file.spread"), (2, 2));
    assert_eq!(log.pair("cross_file.spread.job"), (2, 2));
    log.assert_all_balanced();
}
fn exercise<S>(service: &S)
where
    S: ShardSpreadServicePort<Store>,
{
    assert_eq!(u32::from(service.width()), 1);
    let jobs = CrossFileJobs {
        group_count: Count::from(3_usize),
        registered_work: Count::from(7_usize),
    };
    for fail in [false, true] {
        let session = S::Session::from((service, |ordinal, width| {
            assert_eq!(u32::from(ordinal), 0);
            assert_eq!(u32::from(width), 1);
            if fail {
                Err(CrossFileError::WorkersFailed)
            } else {
                Ok(JobAnswers::default())
            }
        }));
        assert_eq!(
            session.spread(jobs).err(),
            fail.then_some(CrossFileError::WorkersFailed)
        );
    }
}
