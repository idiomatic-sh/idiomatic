//! Construct the sequential adapter behind the scheduler port.

use super::adapter::SchedulerSequentialAdapter;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use instrumentation::Instruments;

/// Bind the caller's inputs to the sequential adapter.
#[must_use = "use the constructed scheduler port"]
pub(crate) fn new<I>(instruments: I) -> impl SchedulerOutboundPort
where
    I: Instruments,
{
    SchedulerSequentialAdapter::new(instruments)
}
