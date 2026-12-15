//! Bind distinct before opening the worker.
use super::interface::DistinctServicePort;
use super::service::DistinctService;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use instrumentation::Instruments;
use ryo_table::row_key::interface::RowKeyServicePort;

use std::rc::Rc;
/// Bind dependencies to group rows by their cell values and retain first occurrences.
pub(crate) fn new<C, G, I>(
    context: Rc<C>,
    grouping: G,
    instruments: I,
) -> impl DistinctServicePort<C, Table = crate::tables::concepts::worker_table::interface::WorkerTable<C>>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    G: RowKeyServicePort,
{
    DistinctService::new(context, grouping, instruments)
}
