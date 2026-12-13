//! Prepare, read and release worker-local table handles through the selected store.

use ryo_table::{PopulationEquality, RowCount, Shape, StoredRead, TableError, Tables};

/// Prepare, read and release worker-local table handles through the selected store.
pub trait WorkerTables<S: Tables> {
    /// Prepare a worker-local store representation of the shared shape.
    fn prepare(&mut self, shape: &Shape) -> S::Prepared;
    /// Open the ordinary reusable output writer.
    fn write(&mut self, shape: &S::Prepared, room: RowCount) -> S::Writer;
    /// Open a writer for copied source columns followed by computed columns.
    fn write_prefix(&mut self, shape: &S::Prepared, source: &impl StoredRead) -> S::Writer;
    /// Open a writer for packed rule answers.
    fn write_answers(&mut self, shape: &S::Prepared, room: RowCount) -> S::AnswerWriter;
    /// Compose ordered pieces of a population, preserving structural refusals.
    ///
    /// # Errors
    /// Returns the store error if a packed column cannot populate the requested shape.
    fn population(
        &mut self,
        shape: &S::Prepared,
        packed: &[&S::Packed],
    ) -> Result<S::Table, TableError>;
    /// Compare actual rows through the store's equality contract.
    fn same_rows(&self, left: &S::Table, right: &S::Table) -> PopulationEquality;
    /// Release a table to the worker.
    fn release(&mut self, value: S::Table);
    /// Lend a full reader independently of the lifetime of the worker borrow.
    fn read<'t>(&mut self, value: &'t S::Table) -> S::Reader<'t>
    where
        S: 't;
}
