//! Operations for worker reader.
use super::types::{WorkerPieces, WorkerReader};
use crate::tables::concepts::worker_table::interface::WorkerTableServicePort;
use crate::tables::concepts::worker_table::types::WorkerTable;

use ryo_table::table::types::CellWord;
use ryo_table::table::types::ColumnNumber;

/// Open views over tables and file pieces.
pub(crate) trait WorkerReaderServicePort<I> {
    /// Borrow a reader without copying the underlying table.
    fn open<'t, C>(&self, table: &'t WorkerTable<C>) -> WorkerReader<'t, C>
    where
        C: WorkerTableServicePort<Kit = I> + 't;
    /// Iterate over candidate pieces for this key.
    fn pieces<'t, C>(
        &self,
        table: &'t WorkerTable<C>,
        column: ColumnNumber,
        key: CellWord,
    ) -> WorkerPieces<'t, C>
    where
        C: WorkerTableServicePort<Kit = I> + 't;
}
