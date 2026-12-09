//! Contract and shared-pool tests for [`SchedulerRayonOverAdapter`].

use super::adapter::SchedulerRayonOverAdapter;
use crate::outbound::scheduler::factory::{SharedPoolConnection, rayon_over as rayon_over_factory};
use crate::outbound::scheduler::fixtures::contract::check;
use crate::outbound::scheduler::fixtures::fake::NoopInstruments;
use crate::outbound::scheduler::types::WorkersAsked;
use rayon::{ThreadPool, ThreadPoolBuilder};

/// Caller-owned wrapper implementing `AsRef<rayon::ThreadPool>` without `Arc` in public API.
struct OwnedPool(ThreadPool);

impl AsRef<ThreadPool> for OwnedPool {
    fn as_ref(&self) -> &ThreadPool {
        &self.0
    }
}

#[test]
fn passes_contract() {
    let pool = OwnedPool(
        ThreadPoolBuilder::new()
            .num_threads(2_usize)
            .build()
            .expect("build rayon pool"),
    );
    let adapter = SchedulerRayonOverAdapter::new(pool, NoopInstruments);
    check(&adapter);

    let second_pool = OwnedPool(
        ThreadPoolBuilder::new()
            .num_threads(1_usize)
            .build()
            .expect("build one-thread pool"),
    );
    let via_factory = rayon_over_factory(second_pool, NoopInstruments);
    check(&via_factory);

    let shared = SharedPoolConnection::new(WorkersAsked::from(2_u32));
    let via_shared = rayon_over_factory(shared, NoopInstruments);
    check(&via_shared);
}
