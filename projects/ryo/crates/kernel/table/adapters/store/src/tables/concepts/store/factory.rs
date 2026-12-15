//! Bind store before opening the worker.
use super::interface::{Operations, StoreServicePort, Transport};
use super::service::StoreService;
use crate::tables::concepts::answer_rows::interface::AnswerRowsServicePort;
use crate::tables::concepts::distinct::interface::DistinctServicePort;
use crate::tables::concepts::packed_table::interface::PackedTableServicePort;
use crate::tables::concepts::packed_words::interface::PackedWordsServicePort;
use crate::tables::concepts::prepared_shape::interface::PreparedShapeServicePort;
use crate::tables::concepts::worker_reader::interface::WorkerReaderServicePort;
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use crate::tables::concepts::worker_writer::interface::WorkerWriterServicePort;
use instrumentation::Instruments;
use ryo_table::table::interface::TableServicePort;

use crate::tables::concepts::worker_table::interface::WorkerTable;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::rc::Rc;
/// Bind dependencies to pack selected columns of a worker table.
pub(crate) fn new<C, I, D, W, E, T, B, S, A, R, H>(
    context: Rc<C>,
    instruments: I,
    operations: Operations<D, S, R, W, A>,
    packing: Transport<E, B, T>,
    share: H,
) -> impl StoreServicePort
+ WorkerTablesServicePort<
    Packed = crate::tables::concepts::packed_table::types::PackedTable,
    Prepared = crate::tables::concepts::prepared_shape::types::PreparedShape,
    Table = WorkerTable<C>,
>
where
    C: WorkerTableServicePort<Kit = I>,
    I: Instruments,
    D: DistinctServicePort<C, Table = WorkerTable<C>>,
    W: WorkerWriterServicePort<C>,
    E: PackedWordsServicePort,
    T: TableServicePort,
    B: PackedTableServicePort,
    S: PreparedShapeServicePort,
    A: AnswerRowsServicePort,
    R: WorkerReaderServicePort<C, Table = WorkerTable<C>>,
{
    StoreService::new(context, instruments, operations, packing, share)
}
