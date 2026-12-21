//! Builds the scheduler adapters, one function each. A factory builds nothing else, chooses nothing, and is called only
//! by an edge.

/// The Rayon scheduler over the pool built by the edge.
#[must_use]
pub fn rayon(pool: super::types::WorkerPool) -> impl super::interface::SchedulerPort {
    super::adapters::rayon::adapter::SchedulerRayonAdapter { pool }
}

/// Builds the scheduler's pool with the requested worker count.
// tastemaker-ignore[idiomatic.arch/port/factory-name]: the edge constructs this resource for the scheduler and the Rayon adapter sets its workers' stack size
#[must_use]
pub fn pool(workers: super::types::WorkerCount) -> super::types::WorkerPool {
    super::adapters::rayon::adapter::built(workers)
}
