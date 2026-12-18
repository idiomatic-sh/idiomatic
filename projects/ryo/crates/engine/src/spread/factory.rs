//! Select serial dispatch for one table implementation.
use super::interface::SpreadServicePort;
use super::service::SerialSpreadService;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Bind the caller's recorder to serial dispatch.
pub fn new<S>(kit: impl Instruments) -> impl SpreadServicePort<S> + Clone
where
    S: Tables,
{
    SerialSpreadService::new(kit)
}
