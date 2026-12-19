//! Pack retained columns with one worker's writer and number translation.
use super::types::{CarryBlock, PackedBlock};
use instrumentation::Instruments;
use ryo_operators::worker_write::interface::WorkerWriteServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// The worker's numbering for one source in the current destination.
pub trait CarryNumbersServicePort {
    /// Resolve the source path in the transfer world, reusing its id or assigning one on first use.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source file cannot be resolved.
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError>;

    /// Resolve the source spelling or reserved absent id in the destination; propagate either word refusal.
    ///
    /// # Errors
    ///
    /// Returns a handoff error when the source word cannot be resolved.
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError>;
}

/// Select a packing session for each transfer.
pub trait PackingServicePort: Send + Sync {
    /// Recorder used for all packed blocks.
    type Kit: Instruments;
    /// Borrow the recorder for a scoped session.
    fn packing_observer(&self) -> &Self::Kit;
    /// Bind the worker writer and this source's number mapping.
    type Session<'a, W, N>: From<(&'a Self, W, &'a mut N)> + PackServicePort<W::Store>
    where
        Self: 'a,
        W: WorkerWriteServicePort + 'a,
        N: CarryNumbersServicePort + 'a;
}
/// Translate retained identifiers without changing row order.
pub trait PackServicePort<S: Tables> {
    /// Stream the packed tables without polling the next block ahead.
    fn carry<'t, B>(
        &mut self,
        home: CellWord,
        blocks: impl IntoIterator<Item = CarryBlock<'t, B, S::Table>>,
    ) -> impl Iterator<Item = Result<PackedBlock<B, S::Packed>, TableError>>
    where
        S::Table: 't;
    /// Pack one translated table.
    /// # Errors
    /// Returns the original validation or store error.
    fn pack(
        &mut self,
        table: &S::Table,
        home: CellWord,
        retained: &[ColumnNumber],
    ) -> Result<S::Packed, TableError>;
}
