//! The `pack_tables` contract.

use crate::stored_read::interface::StoredReadServicePort;
use crate::table::errors::TableError;
use crate::table::types::CellWord;
use crate::table::types::PackedColumn;
use crate::table_columns::interface::TableColumnsServicePort;
/// Reading a worker table and packing its columns for transport.
pub trait PackTablesServicePort {
    /// A table: a shared handle; a clone never copies cells.
    type Table: Clone;
    /// A file's carried table, the form that leaves its worker (build 139's `CarriedBlock`, read as a `SharedBlock`);
    /// read in place on any thread. Each receiving worker block retains its own first-probe postings.
    type Packed: Send + Sync + 'static;
    /// Borrow the in-place reader for a packed block.
    fn packed<'a>(
        &self,
        packed: &'a Self::Packed,
    ) -> impl StoredReadServicePort + 'a + use<'a, Self>
    where
        Self: 'a;
    /// Borrows sequential columns for a transfer; all numbering decisions stay with the caller.
    fn columns<'t>(
        &self,
        table: &'t Self::Table,
    ) -> impl TableColumnsServicePort + Copy + 't + use<'t, Self>
    where
        Self: 't;
    /// Packs one descriptor per source column, preserving shape and row count.
    /// Empty tables can lend their shape with a lazy descriptor iterator.
    /// Compact eligible values and adopt full-width buffers directly when required.
    ///
    /// # Errors
    ///
    /// Returns a width or length mismatch if the columns do not match the source dimensions.
    fn pack(
        &mut self,
        table: &Self::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<Self::Packed, TableError>;
}
