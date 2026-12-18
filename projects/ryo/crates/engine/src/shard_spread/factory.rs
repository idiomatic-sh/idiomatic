//! Select serial dispatch for one table implementation.
use super::interface::ShardSpreadServicePort;
use super::service::ShardSpreadService;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Bind the caller's recorder to serial dispatch.
pub fn new<S>(kit: impl Instruments) -> impl ShardSpreadServicePort<S> + Clone
where
    S: Tables,
{
    ShardSpreadService::new(kit)
}
