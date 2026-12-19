//! The `worker_write` contract.

use crate::worker_write::types::WordBindingSlot;
use ryo_table::table::types::WordMap;
use ryo_table::{
    pack_tables::interface::PackTablesServicePort as PackTables,
    table::{
        errors::TableError,
        schema::Shape,
        types::{CellWord, PackedColumn, RowCount},
    },
    table_columns::interface::TableColumnsServicePort as TableColumns,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Writes allowed while the worker retains its prepared shapes and live table handles.
/// Only a validated provider slot can receive a word map, and only on its first binding.
pub trait WorkerWriteServicePort {
    /// The worker's selected table implementation.
    type Store: Tables;
    /// Prepare a shape using this worker's table representation.
    fn prepare(&mut self, shape: &Shape) -> <Self::Store as Tables>::Prepared;
    /// Open a table writer with room for the expected rows.
    fn write(
        &mut self,
        shape: &<Self::Store as Tables>::Prepared,
        room: RowCount,
    ) -> <Self::Store as Tables>::Writer;
    /// Open an untranslated provider fill.
    fn write_filled(
        &mut self,
        shape: &<Self::Store as Tables>::Prepared,
    ) -> <Self::Store as Tables>::Filler;
    /// Open a rule answer writer.
    fn write_answers(
        &mut self,
        shape: &<Self::Store as Tables>::Prepared,
        room: RowCount,
    ) -> <Self::Store as Tables>::AnswerWriter;
    /// Give up one owned table handle. A frame or caller retaining another
    /// handle can still read it. Storage is reusable after the final release.
    fn release(&mut self, table: <Self::Store as PackTables>::Table);
    /// Compose ordered pieces into a population.
    ///
    /// # Errors
    /// Returns the store's refusal when columns disagree with the requested shape.
    fn population(
        &mut self,
        shape: &<Self::Store as Tables>::Prepared,
        packed: &[&<Self::Store as PackTables>::Packed],
    ) -> Result<<Self::Store as PackTables>::Table, TableError>;
    /// Inspect a validated fill before translating its dictionary.
    fn raw<'t>(
        &self,
        slot: &'t <Self::Store as Tables>::Validated,
    ) -> impl TableColumns + Copy + 't + use<'t, Self>
    where
        Self::Store: 't;
    /// Narrow the loan so the caller can keep using its writer after a binding.
    fn reborrow(&mut self) -> impl WorkerWriteServicePort<Store = Self::Store> + '_;
    /// Lend one installation if the validated fill has no map yet.
    fn word_slot<'a>(
        self,
        slot: &'a <Self::Store as Tables>::Validated,
    ) -> WordBindingSlot<impl FnOnce(WordMap) + 'a>
    where
        Self::Store: 'a,
        Self: 'a;
    /// Share the validated table with the selected translation applied.
    fn bound(
        &self,
        slot: &<Self::Store as Tables>::Validated,
    ) -> <Self::Store as PackTables>::Table;
    /// Inspect columns before packing a table.
    fn columns<'t>(
        &self,
        table: &'t <Self::Store as PackTables>::Table,
    ) -> impl TableColumns + Copy + 't + use<'t, Self>
    where
        Self::Store: 't;
    /// Pack the selected and translated columns for transport.
    ///
    /// # Errors
    /// Returns a width or length mismatch if the descriptors do not fit the table.
    fn pack(
        &mut self,
        table: &<Self::Store as PackTables>::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<<Self::Store as PackTables>::Packed, TableError>;
}
