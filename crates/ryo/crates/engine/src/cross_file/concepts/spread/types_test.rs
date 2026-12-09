//! Unit tests for `CrossFileJobs` and `JobAnswers` ordering and appending.

use super::types::{CrossFileJobs, JobAnswers};
use crate::cross_file::types::{CrossFileAnswer, ShardCount, ShardOrdinal};
use crate::scan::concepts::outcomes::types::RuleAnswer;
use crate::scan::types::RequestPlace;
use instrumentation::Off;
use ryo_operators::RuleOrdinal;
use ryo_store::{ColumnPoolService, Store};
use ryo_table::Count;

type TestStore = Store<ColumnPoolService<Off>, Off>;

fn empty_answer(req: u32, rule: u32) -> CrossFileAnswer<TestStore> {
    CrossFileAnswer {
        request: RequestPlace::from(req),
        rule: RuleOrdinal::from(rule),
        answer: RuleAnswer::Empty {
            partial: Vec::new(),
        },
        skipped: Box::new([]),
        partial: Box::new([]),
    }
}

#[test]
fn job_answers_append_restores_original_order() {
    let mut shard_a = JobAnswers::<TestStore>::new();
    shard_a.push_tagged(Count::from(2_usize), empty_answer(2, 10));
    shard_a.push_tagged(Count::from(0_usize), empty_answer(0, 10));

    let mut shard_b = JobAnswers::<TestStore>::default();
    shard_b.push_tagged(Count::from(1_usize), empty_answer(1, 20));

    shard_a.append(shard_b);
    assert_eq!(shard_a.len(), Count::from(3_usize));

    let ordered = shard_a.into_ordered();
    assert_eq!(ordered.len(), 3_usize);
    assert_eq!(ordered[0].request, RequestPlace::from(0_u32));
    assert_eq!(ordered[1].request, RequestPlace::from(1_u32));
    assert_eq!(ordered[2].request, RequestPlace::from(2_u32));
}

#[test]
fn cross_file_jobs_exposes_counts_and_dispatches_shards() {
    let runner = |ordinal: ShardOrdinal, width: ShardCount| {
        let mut answers = JobAnswers::<TestStore>::new();
        answers.push_tagged(
            Count::from(usize::try_from(u32::from(ordinal)).unwrap_or(0)),
            empty_answer(u32::from(ordinal), u32::from(width)),
        );
        Ok(answers)
    };
    let jobs = CrossFileJobs::new(Count::from(4_usize), Count::from(130_usize), &runner);
    assert_eq!(jobs.group_count(), Count::from(4_usize));
    assert_eq!(jobs.registered_work(), Count::from(130_usize));

    let mut all = JobAnswers::new();
    all.append(
        jobs.run_shard(ShardOrdinal::from(1_u32), ShardCount::from(2_u32))
            .expect("shard 1 succeeds"),
    );
    all.append(
        jobs.run_shard(ShardOrdinal::from(0_u32), ShardCount::from(2_u32))
            .expect("shard 0 succeeds"),
    );
    let ordered = all.into_ordered();
    assert_eq!(ordered[0].request, RequestPlace::from(0_u32));
    assert_eq!(ordered[1].request, RequestPlace::from(1_u32));
}
