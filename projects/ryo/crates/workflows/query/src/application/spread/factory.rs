//! Bind the scheduler and recorder selected for cross-file queries.

use super::interface::SpreadServicePort;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Keep the scheduler and instruments for the lifetime of the engine service.
pub(crate) fn new<T>(
    scheduler: impl SchedulerOutboundPort,
    instruments: impl Instruments,
) -> impl SpreadServicePort<T>
where
    T: Tables,
{
    super::service::SpreadService::new(scheduler, instruments)
}
