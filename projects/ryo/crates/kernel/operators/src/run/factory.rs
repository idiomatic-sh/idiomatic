//! Bind the worker to the caller's recursive driver, table store and recorder.
use super::concepts::run_driver::interface::RunDriverServicePort;
use super::interface::RunServicePort;
use super::service::RunService;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Open one worker with the selected producer policy and worker-local store.
pub fn new<S, D, I>(
    driver: D,
    store: S,
    instruments: I,
) -> impl RunServicePort<S, Prefix = D::Prefix>
where
    S: Tables,
    D: RunDriverServicePort<S>,
    I: Instruments,
{
    RunService::new(driver, store, instruments)
}
