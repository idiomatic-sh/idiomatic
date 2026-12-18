//! Unit tests for `CrossFileJobs` and `JobAnswers` ordering and appending.

use super::interface::{DispatchServicePort as _, ShardSpreadServicePort};
use super::types::{CrossFileJobs, JobAnswers, TaggedAnswer};
use crate::cross_file::types::{CrossFileAnswer, ShardCount, ShardOrdinal};
use crate::scan::types::RuleAnswer;

use crate::scan::service_test::fake_store::Store;
use crate::scan::types::RequestPlace;
use instrumentation::Off;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

type TestStore = Store;
type TestAnswers = <Store as WorkerTablesServicePort>::Answers;

fn empty_answer(req: u32, rule: u32) -> CrossFileAnswer<TestAnswers> {
    CrossFileAnswer {
        request: RequestPlace::from(req),
        rule: RuleOrdinal::from(rule),
        answer: RuleAnswer::Empty {
            partial: Vec::default(),
        },
        skipped: Box::new([]),
        partial: Box::new([]),
    }
}

#[test]
fn job_answers_append_restores_original_order() {
    let mut shard_a = JobAnswers::<TestAnswers>::default();
    shard_a.entries.push(TaggedAnswer {
        order: Count::from(2_usize),
        answer: empty_answer(2, 10),
    });
    shard_a.entries.push(TaggedAnswer {
        order: Count::from(0_usize),
        answer: empty_answer(0, 10),
    });

    let mut shard_b = JobAnswers::<TestAnswers>::default();
    shard_b.entries.push(TaggedAnswer {
        order: Count::from(1_usize),
        answer: empty_answer(1, 20),
    });

    shard_a += shard_b;
    assert_eq!(Count::from(shard_a.entries.len()), Count::from(3_usize));

    let ordered = Vec::from(shard_a);
    assert_eq!(ordered.len(), 3_usize);
    assert_eq!(ordered[0].request, RequestPlace::from(0_u32));
    assert_eq!(ordered[1].request, RequestPlace::from(1_u32));
    assert_eq!(ordered[2].request, RequestPlace::from(2_u32));
}

#[test]
fn cross_file_jobs_exposes_counts_and_dispatches_shards() {
    check_jobs(&super::factory::new::<TestStore>(Off));
}

fn check_jobs<Policy>(policy: &Policy)
where
    Policy: ShardSpreadServicePort<TestStore>,
{
    let runner = |ordinal: ShardOrdinal, width: ShardCount| {
        let mut answers = JobAnswers::<TestAnswers>::default();
        answers.entries.push(TaggedAnswer {
            order: Count::from(usize::try_from(u32::from(ordinal)).unwrap_or(0)),
            answer: empty_answer(u32::from(ordinal), u32::from(width)),
        });
        Ok(answers)
    };
    let jobs = CrossFileJobs {
        group_count: Count::from(4_usize),
        registered_work: Count::from(130_usize),
    };
    assert_eq!(jobs.group_count, Count::from(4_usize));
    assert_eq!(jobs.registered_work, Count::from(130_usize));
    let all = Policy::Session::from((policy, runner))
        .spread(jobs)
        .expect("serial shard");
    let ordered = Vec::from(all);
    assert_eq!(ordered[0].request, RequestPlace::from(0_u32));
    assert_eq!(ordered[0].rule, RuleOrdinal::from(1_u32));
}
