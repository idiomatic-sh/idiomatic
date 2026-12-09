//! Unit tests for `SerialSpread` instrumentation and error propagation.

use super::interface::CrossFileSpread as _;
use super::service::SerialSpread;
use super::types::{CrossFileJobs, JobAnswers};
use crate::cross_file::errors::CrossFileError;
use crate::cross_file::service_test::fake_store::FakeStore;
use crate::cross_file::types::{CrossFileAnswer, CrossFilePoint, ShardCount, ShardOrdinal};
use crate::scan::concepts::outcomes::types::RuleAnswer;
use crate::scan::types::RequestPlace;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_operators::RuleOrdinal;
use ryo_table::Count;
use std::sync::{Arc, Mutex};

type TestStore = FakeStore;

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
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(point);
    }

    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {
        let mut guard = self
            .leaves
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard += 1_usize;
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

#[test]
fn serial_spread_runs_single_shard_and_balances_points() {
    let kit = PointTracker::default();
    let spread = SerialSpread::new(kit.clone());
    let runner = |ordinal: ShardOrdinal, width: ShardCount| {
        assert_eq!(ordinal, ShardOrdinal::from(0_u32));
        assert_eq!(width, ShardCount::from(1_u32));
        let mut out = JobAnswers::<TestStore>::new();
        out.push_tagged(
            Count::from(0_usize),
            CrossFileAnswer {
                request: RequestPlace::from(0_u32),
                rule: RuleOrdinal::from(1_u32),
                answer: RuleAnswer::Empty {
                    partial: Vec::new(),
                },
                skipped: Box::new([]),
                partial: Box::new([]),
            },
        );
        Ok(out)
    };
    let jobs = CrossFileJobs::new(Count::from(2_usize), Count::from(128_usize), &runner);
    let answers = spread.spread(jobs).expect("serial spread succeeds");
    assert_eq!(answers.into_ordered().len(), 1_usize);

    let entered = kit
        .points
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(
        entered,
        vec![
            CrossFilePoint::Spread.into(),
            CrossFilePoint::SpreadJob.into()
        ]
    );
    assert_eq!(
        *kit.leaves
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        2_usize
    );
}

#[test]
fn serial_spread_propagates_worker_failure() {
    let spread = SerialSpread::new(Off);
    let runner = |_ordinal: ShardOrdinal,
                  _width: ShardCount|
     -> Result<JobAnswers<TestStore>, CrossFileError> {
        Err(CrossFileError::WorkersFailed)
    };
    let jobs = CrossFileJobs::new(Count::from(1_usize), Count::from(1_usize), &runner);
    assert_eq!(
        spread.spread(jobs).err(),
        Some(CrossFileError::WorkersFailed)
    );
}
