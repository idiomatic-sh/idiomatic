//! The rayon adapter of the job scheduling port: the port's contract rows run through it, then the cases specific to it.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use crate::outbound::job_scheduling::interface::JobSchedulingOutboundPort;
use rayon::ThreadPoolBuilder;
use ryo_language::Count;
use ryo_replay::PointProbe;
use std::sync::atomic::{AtomicBool, Ordering};

/// What a row of the cases asks of the adapter: how many threads the pool it is called inside has.
type Input = usize;
/// Whether all jobs ran on that pool and returned indexed results in input order.
type Value = bool;
/// Running jobs is never refused.
type Failure = ();

/// The rows of what is specific to this adapter.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("the_callers_pool_returns_indexed_results_in_input_order"),
    word: Word::Succeeds,
    input: || 2,
    expect: Expect::Value(true),
}];

/// Runs jobs with the adapter inside a pool of `threads`, and answers whether each ran on one of that pool's workers.
fn subject(threads: Input) -> Value {
    let Ok(pool) = ThreadPoolBuilder::new().num_threads(threads).build() else {
        return false;
    };
    let inside = AtomicBool::new(true);
    let items: Vec<u32> = (0..16_u32).collect();
    let adapter = super::factory::new(QuietKit);
    let results = pool.install(|| {
        run(&adapter, &items, |index, item| {
            if rayon::current_thread_index().is_none_or(|worker| worker >= threads) {
                inside.store(false, Ordering::Relaxed);
            }
            (usize::from(index), *item)
        })
    });
    inside.load(Ordering::Relaxed) && results.into_iter().eq(items.into_iter().enumerate())
}

#[test]
fn succeeds() {
    crate::outbound::job_scheduling::fixtures::contract::check(&super::factory::new(QuietKit));
    cases::run(CASES, Word::Succeeds, |threads| Ok(subject(threads)));
    let wiring = [Case {
        name: CaseName("factory_uses_the_callers_recorder"),
        word: Word::Succeeds,
        input: || {
            PointProbe::new(
                "ryo_rust::outbound::job_scheduling::adapters::rayon::adapter::JobSchedulingRayonAdapter.run",
            )
        },
        expect: Expect::Value(vec![7, 3, 7]),
    }];
    cases::run(&wiring, Word::Succeeds, |input| {
        Ok::<_, ()>(factory_uses_the_callers_recorder(&input))
    });
}

fn factory_uses_the_callers_recorder(point: &PointProbe) -> Vec<usize> {
    let adapter = super::factory::new(point.worker());
    point
        .verify_once(|| run(&adapter, &[7_usize, 2, 5], |at, n| usize::from(at) + n))
        .expect("one measured run")
}

fn run<S, T, R, F>(worker: &S, items: &[T], job: F) -> Vec<R>
where
    S: JobSchedulingOutboundPort,
    T: Sync,
    R: Send,
    F: Fn(Count, &T) -> R + Send + Sync,
{
    S::Bound::from((worker.as_ref(), job)).run(items).0
}
