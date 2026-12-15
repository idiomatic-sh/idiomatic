//! Bind worker writer before opening the worker.
use super::interface::WorkerWriterServicePort;
use super::service::WorkerWriterService;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use instrumentation::Instruments;

use std::rc::Rc;
/// Bind dependencies to open pooled, retained and provider-owned table writers.
pub(crate) fn new<C, I>(context: Rc<C>, instruments: I) -> impl WorkerWriterServicePort<C>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
{
    WorkerWriterService::new(context, instruments)
}
