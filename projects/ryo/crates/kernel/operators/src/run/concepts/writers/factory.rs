//! Bind a writer to the active store, its prepared output and the installed recorder.
use super::interface::WritersServicePort;
use super::service::WritersService;
use instrumentation::Instruments;
use ryo_table::table::types::RowCount;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Defer opening the physical output until the first row, column or nonempty batch.
pub(crate) fn new<'a, I, S>(
    instruments: &'a I,
    store: &'a mut S,
    shape: &'a S::Prepared,
    room: RowCount,
) -> impl WritersServicePort<Table = S::Table> + 'a
where
    I: Instruments,
    S: Tables,
{
    WritersService::new(instruments, store, shape, room)
}
