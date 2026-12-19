//! Bind the scheduler and recorder selected for cross-file queries.
use super::interface::SpreadServicePort;
use super::service::SpreadService;
use super::types::ShardCap;
use crate::outbound::scheduler::interface::SchedulerOutboundPort;
use crate::outbound::scheduler::types::SelectedScheduler;
use core::ops::Deref;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Keep the scheduler, cross-file shard cap, and instruments for the lifetime of the engine service.
pub(crate) fn new<T, S, R>(
    scheduler: SelectedScheduler<S, R>,
    cap: ShardCap,
    instruments: impl Instruments,
) -> impl SpreadServicePort<T>
where
    T: Tables,
    S: Deref<Target: SchedulerOutboundPort> + Send + Sync,
    R: Deref<Target: SchedulerOutboundPort> + Send + Sync,
{
    SpreadService::new(scheduler, cap, instruments)
}
