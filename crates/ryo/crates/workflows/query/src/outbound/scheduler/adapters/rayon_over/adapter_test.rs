//! Contract and shared-pool tests for [`SchedulerRayonOverAdapter`].

use super::adapter::SchedulerRayonOverAdapter;
use crate::outbound::scheduler::factory::rayon_over as rayon_over_factory;
use crate::outbound::scheduler::fixtures::contract::check;
use crate::outbound::scheduler::fixtures::fake::NoopInstruments;
use crate::outbound::scheduler::interface::SchedulerPort as _;
use crate::outbound::scheduler::types::WorkerCount;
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
    assert_eq!(adapter.workers(), WorkerCount::from(2_u32));
    check(&adapter);

    let second_pool = OwnedPool(
        ThreadPoolBuilder::new()
            .num_threads(1_usize)
            .build()
            .expect("build one-thread pool"),
    );
    let via_factory = rayon_over_factory(second_pool, NoopInstruments);
    assert_eq!(via_factory.workers(), WorkerCount::from(1_u32));
    check(&via_factory);
}
