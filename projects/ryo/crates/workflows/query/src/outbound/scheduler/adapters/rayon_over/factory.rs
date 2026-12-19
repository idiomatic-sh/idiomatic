//! Construct the rayon over adapter behind the scheduler port.

use super::adapter::SchedulerRayonOverAdapter;
use super::connection::OwnedPoolConnection;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::WorkersAsked;
use instrumentation::Instruments;

/// Bind a fresh Rayon thread pool sized from `workers` and `instruments` to the scheduler port.
#[must_use = "use the constructed scheduler port"]
pub(crate) fn new<I>(workers: WorkersAsked, instruments: I) -> impl SchedulerOutboundPort
where
    I: Instruments,
{
    SchedulerRayonOverAdapter::new(OwnedPoolConnection::new(workers), instruments)
}
