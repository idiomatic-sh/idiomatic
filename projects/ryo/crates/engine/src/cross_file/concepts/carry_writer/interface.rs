//! The bound worker's transfer operation.
use crate::scan::concepts::crossing_origins::types::{CarrySource, CarryTable};
use ryo_relations::cells::types::FileId;
use ryo_table::table::errors::TableError;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Consume the current file's packing loan exactly once.
pub trait CarryWriterServicePort<S: Tables> {
    /// Publish blocks in order until the first error.
    /// # Errors
    /// Returns the first numbering or packing failure.
    fn carry<'t>(
        self,
        source: CarrySource<'_>,
        file: FileId,
        tables: impl IntoIterator<Item = CarryTable<'t, S::Table>>,
    ) -> Result<(), TableError>
    where
        S::Table: 't;
}
