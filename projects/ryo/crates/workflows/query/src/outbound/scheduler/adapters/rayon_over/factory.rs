//! Construct the rayon over adapter behind the scheduler port.

use super::adapter::SchedulerRayonOverAdapter;
use super::connection::PoolConnection;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the rayon over adapter.
#[must_use = "use the constructed scheduler port"]
pub(crate) fn new<P, I>(pool: P, instruments: I) -> impl SchedulerOutboundPort
where
    I: Instruments,
    P: PoolConnection,
{
    SchedulerRayonOverAdapter::new(pool, instruments)
}
