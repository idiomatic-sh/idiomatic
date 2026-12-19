//! Unit tests for `ShardSpreadService` instrumentation and error propagation.
use super::interface::{DispatchServicePort as _, ShardSpreadServicePort};
use super::types::{CrossFileJobs, JobAnswers, TaggedAnswer};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::types::{CrossFileAnswer, CrossFilePoint, ShardCount, ShardOrdinal};
use crate::scan::types::RuleAnswer;

use crate::scan::service_test::fake_store::Store;
use crate::scan::types::RequestPlace;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::sync::{Arc, Mutex, PoisonError};

type TestStore = Store;
type TestAnswers = <Store as WorkerTablesServicePort>::Answers;

#[derive(Clone, Default)]
struct PointTracker {
    points: Arc<Mutex<Vec<PointName>>>,
    leaves: Arc<Mutex<usize>>,
}

impl Instruments for PointTracker {
    type Start = ();

    fn enter(&self, point: PointName) -> Self::Start {
        self.points
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(point);
    }

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {
        let mut guard = self.leaves.lock().unwrap_or_else(PoisonError::into_inner);
        *guard += 1_usize;
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

#[test]
fn serial_spread_runs_single_shard_and_balances_points() {
    let kit = PointTracker::default();
    let spread = super::factory::new::<TestStore>(kit.clone());
    check(&spread);
    let entered = kit
        .points
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert_eq!(
        entered,
        vec![
            CrossFilePoint::Spread.into(),
            CrossFilePoint::SpreadJob.into()
        ]
    );
    assert_eq!(
        *kit.leaves.lock().unwrap_or_else(PoisonError::into_inner),
        2_usize
    );
}

fn check<Policy>(spread: &Policy)
where
    Policy: ShardSpreadServicePort<TestStore>,
{
    let runner = |ordinal: ShardOrdinal, width: ShardCount| {
        assert_eq!(ordinal, ShardOrdinal::from(0_u32));
        assert_eq!(width, ShardCount::from(1_u32));
        let mut out = JobAnswers::<TestAnswers>::default();
        out.entries.push(TaggedAnswer {
            order: Count::from(0_usize),
            answer: CrossFileAnswer {
                request: RequestPlace::from(0_u32),
                rule: RuleOrdinal::from(1_u32),
                answer: RuleAnswer::Empty {
                    partial: Vec::new(),
                },
                skipped: Box::new([]),
                partial: Box::new([]),
            },
        });
        Ok(out)
    };
    let jobs = CrossFileJobs {
        group_count: Count::from(2_usize),
        registered_work: Count::from(128_usize),
    };
    let answers = Policy::Session::from((spread, runner))
        .spread(jobs)
        .expect("serial spread succeeds");
    assert_eq!(Vec::from(answers).len(), 1_usize);
}
#[test]
fn serial_spread_propagates_worker_failure() {
    let spread = super::factory::new::<TestStore>(Off);
    check_failure(&spread);
}
fn check_failure<Policy>(spread: &Policy)
where
    Policy: ShardSpreadServicePort<TestStore>,
{
    let runner = |_ordinal: ShardOrdinal,
                  _width: ShardCount|
     -> Result<JobAnswers<TestAnswers>, CrossFileError> {
        Err(CrossFileError::WorkersFailed)
    };
    let jobs = CrossFileJobs {
        group_count: Count::from(1_usize),
        registered_work: Count::from(1_usize),
    };
    assert_eq!(
        Policy::Session::from((spread, runner)).spread(jobs).err(),
        Some(CrossFileError::WorkersFailed)
    );
}
