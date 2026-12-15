//! `query`'s `scheduler` provider variant benchmark comparing `rayon`, `rayon_over`, and `sequential`.
use crate::outbound::corpus::memory::InnerOff;
use divan::Bencher;
use ryo_query::outbound::scheduler::factory as scheduler_factory;
use ryo_query::outbound::scheduler::factory::SharedPoolConnection;
use ryo_query::outbound::scheduler::interface::SchedulerOutboundPort as _;
use ryo_query::outbound::scheduler::types::WorkersAsked;

/// Number of jobs scheduled per iteration.
const JOBS: usize = 32;

/// Every scheduler adapter built by `scheduler::factory`.
#[derive(Clone, Copy, Debug)]
enum Variant {
    /// Owned Rayon thread pool adapter.
    Rayon,
    /// Shared caller-supplied Rayon thread pool adapter.
    RayonOver,
    /// Inline sequential adapter.
    Sequential,
}

impl Variant {
    /// Every adapter variant measured back to back.
    const ALL: [Self; 3] = [Self::Rayon, Self::RayonOver, Self::Sequential];
}

/// Runs `JOBS` small jobs on each `scheduler` adapter variant.
#[divan::bench(args = Variant::ALL)]
fn spread_jobs(bencher: Bencher<'_, '_>, variant: Variant) {
    let jobs: Vec<u64> = (0..u64::try_from(JOBS).unwrap_or(0)).collect();
    match variant {
        Variant::Rayon => {
            let adapter = scheduler_factory::rayon(WorkersAsked::from(2_u32), InnerOff);
            bencher.bench_local(|| {
                adapter
                    .spread(jobs.clone(), |_job, item| item.wrapping_mul(3))
                    .map_or(0, |out| out.values.iter().sum::<u64>())
            });
        }
        Variant::RayonOver => {
            let pool = SharedPoolConnection::new(WorkersAsked::from(2_u32));
            let adapter = scheduler_factory::rayon_over(pool, InnerOff);
            bencher.bench_local(|| {
                adapter
                    .spread(jobs.clone(), |_job, item| item.wrapping_mul(3))
                    .map_or(0, |out| out.values.iter().sum::<u64>())
            });
        }
        Variant::Sequential => {
            let adapter = scheduler_factory::sequential(InnerOff);
            bencher.bench_local(|| {
                adapter
                    .spread(jobs.clone(), |_job, item| item.wrapping_mul(3))
                    .map_or(0, |out| out.values.iter().sum::<u64>())
            });
        }
    }
}
