//! The job scheduling port, implemented with rayon: the jobs are spread over the workers of the pool the caller runs on, the one the engine
//! installs around the language's work, or rayon's global pool outside one. No pool is built here.

use crate::domain::language::constants::COUNT_JOBS;
use crate::outbound::job_scheduling::interface::JobSchedulingOutboundPort;
use crate::outbound::job_scheduling::types::JobResults;
use rayon::prelude::*;
use ryo_language::Count;
use ryo_language::CountName;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::PointName;

/// The rayon job scheduling adapter.
#[derive(Debug)]
pub(super) struct JobSchedulingRayonAdapter<I, F = ()> {
    /// Current pass. The root cannot run until this job is bound.
    job: F,
    /// The kit bound when the provider constructs the scheduler.
    kit: I,
}

impl<I: Instruments> JobSchedulingRayonAdapter<I> {
    /// Bind the caller's measuring kit.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit, job: () }
    }
}

impl<I, J> AsRef<I> for JobSchedulingRayonAdapter<I, J> {
    fn as_ref(&self) -> &I {
        &self.kit
    }
}
impl<I: Instruments, F> From<(&I, F)> for JobSchedulingRayonAdapter<I, F> {
    fn from((scheduler, job): (&I, F)) -> Self {
        Self {
            kit: scheduler.clone(),
            job,
        }
    }
}

impl<I: Instruments, J: Send + Sync> JobSchedulingOutboundPort<J>
    for JobSchedulingRayonAdapter<I, J>
{
    type Policy = I;
    type Bound<F: Send + Sync> = JobSchedulingRayonAdapter<I, F>;
    fn run<T, R>(&self, items: &[T]) -> JobResults<R>
    where
        T: Sync,
        R: Send,
        J: Fn(Count, &T) -> R + Sync,
    {
        JobResults(self.kit.measure_with_counts(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(JobSchedulingRayonAdapter.run)
            )),
            &[MeasurementCount {
                name: CountName::from(COUNT_JOBS),
                value: u64::try_from(items.len()).unwrap_or(u64::MAX).into(),
            }],
            || {
                items
                    .par_iter()
                    .enumerate()
                    .map(|(at, item)| (self.job)(Count::from(at), item))
                    .collect()
            },
        ))
    }
}
