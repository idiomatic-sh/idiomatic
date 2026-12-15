//! Builds the `scheduler` port adapters by constructor injection.

use super::adapters::rayon_over::connection::OwnedPoolConnection;
use super::interface::SchedulerOutboundPort;
use super::types::WorkersAsked;
use instrumentation::Instruments;

pub use super::adapters::rayon_over::connection::PoolConnection;
pub use super::adapters::rayon_over::connection::SharedPoolConnection;

/// Builds a Rayon-backed scheduler owning its own thread pool sized once from `workers`.
#[must_use = "use the returned Rayon scheduler adapter as a SchedulerOutboundPort"]
pub fn rayon<I>(workers: WorkersAsked, kit: I) -> impl SchedulerOutboundPort
where
    I: Instruments,
{
    super::adapters::rayon_over::factory::new(OwnedPoolConnection::new(workers), kit)
}

/// Builds a Rayon-backed scheduler borrowing or sharing a caller-supplied pool handle without
/// exposing `Arc` in the public API.
#[must_use = "use the returned shared-pool scheduler adapter as a SchedulerOutboundPort"]
pub fn rayon_over<P, I>(pool: P, kit: I) -> impl SchedulerOutboundPort
where
    P: PoolConnection + 'static,
    I: Instruments,
{
    super::adapters::rayon_over::factory::new(pool, kit)
}

/// Builds a single-threaded sequential scheduler running every job inline in deterministic order.
#[must_use = "use the returned sequential scheduler adapter as a SchedulerOutboundPort"]
pub fn sequential<I>(kit: I) -> impl SchedulerOutboundPort
where
    I: Instruments,
{
    super::adapters::sequential::factory::new(kit)
}
