//! The rayon adapter of the job scheduling port: the port's contract rows run through it, then the cases specific to it.

use super::adapter::JobSchedulingRayonAdapter;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::outbound::job_scheduling::fixtures::contract::check;
use crate::outbound::job_scheduling::interface::JobSchedulingPort as _;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a row of the cases asks of the adapter: how many threads the pool it is called inside has.
type Input = usize;
/// Whether every job ran on a worker of that pool.
type Value = bool;
/// Running jobs is never refused.
type Failure = ();

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("the_jobs_run_on_the_pool_the_caller_runs_on"),
    word: Word::Succeeds,
    input: || 2,
    expect: Expect::Value(true),
}];

/// Runs jobs with the adapter inside a pool of `threads`, and answers whether each ran on one of that pool's workers.
fn subject(threads: Input) -> Value {
    let Ok(pool) = rayon::ThreadPoolBuilder::new().num_threads(threads).build() else {
        return false;
    };
    let inside = AtomicBool::new(true);
    let items: Vec<u32> = (0..16_u32).collect();
    pool.install(|| {
        let _results = JobSchedulingRayonAdapter.run(&items, &|_, _| {
            if rayon::current_thread_index().is_none_or(|index| index >= threads) {
                inside.store(false, Ordering::Relaxed);
            }
        });
    });
    inside.load(Ordering::Relaxed)
}

#[test]
fn succeeds() {
    check(&JobSchedulingRayonAdapter);
    run(CASES, Word::Succeeds, |threads| Ok(subject(threads)));
}
