//! What every `job_scheduling` adapter must pass.
use super::super::interface::JobSchedulingOutboundPort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use ryo_language::Count;
use std::sync::atomic::{AtomicU32, Ordering};

/// What a row of the contract is given: how many jobs to run.
type Input = u32;
/// The job each run was for, in order: every job once.
type Value = &'static [u32];
/// What a row of the contract expects when it is refused: running jobs is never refused.
type Failure = ();

/// The contract's rows: a name, one case word, an input and the expected value or error variant.
pub(crate) const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("every_job_runs_once"),
        word: Word::Succeeds,
        input: || 8,
        expect: Expect::Value(&[0, 1, 2, 3, 4, 5, 6, 7]),
    },
    Case {
        name: CaseName("no_jobs_run_no_job"),
        word: Word::Succeeds,
        input: || 0,
        expect: Expect::Value(&[]),
    },
];

/// Runs `count` jobs through one implementation, returning each job's turn order.
pub(crate) fn turns<S>(adapter: &S, count: u32) -> Vec<u32>
where
    S: JobSchedulingOutboundPort,
{
    let next = AtomicU32::new(0);
    let items: Vec<u32> = (0..count).collect();
    S::Bound::from((adapter.as_ref(), |_, _: &u32| {
        next.fetch_add(1, Ordering::Relaxed)
    }))
    .run(&items)
    .0
}

/// Runs the contract's rows against one implementation: the fake, or an adapter.
///
/// # Panics
///
/// When the implementation breaks the contract.
pub(crate) fn check(adapter: &impl JobSchedulingOutboundPort) {
    cases::run(CASES, Word::Succeeds, |count| {
        let mut ran = turns(adapter, count);
        ran.sort_unstable();
        let leaked: &'static [u32] = Box::leak(ran.into_boxed_slice());
        Ok(leaked)
    });
    failed_item_keeps_its_index(adapter);
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// A failed item stays in its input slot without dropping later answers.
fn failed_item_keeps_its_index<S>(adapter: &S)
where
    S: JobSchedulingOutboundPort,
{
    let pass = S::Bound::from((adapter.as_ref(), |at: Count, value: &u32| {
        if *value == 0 {
            Err(usize::from(at))
        } else {
            Ok(*value)
        }
    }));
    assert_eq!(pass.run(&[9_u32, 0, 3]).0, [Ok(9), Err(1), Ok(3)]);
}
