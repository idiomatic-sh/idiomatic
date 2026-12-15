//! Borrow the active tree and worker tables for read-only absence probes.
use super::interface::SetsServicePort;
use super::service::SetsService;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::types::FileBuffers;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Bind probes to the worker's recorder and existing file state.
pub(crate) fn new<'a, S>(
    instruments: &'a impl Instruments,
    buffers: &'a FileBuffers<S>,
    inputs: &'a impl PlanInputsServicePort<S>,
) -> impl SetsServicePort + 'a
where
    S: WorkerTablesServicePort,
{
    SetsService::new(instruments, buffers, inputs)
}
