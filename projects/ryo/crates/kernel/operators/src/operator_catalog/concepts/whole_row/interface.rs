//! The `whole_row` contract.

use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};

/// Read from a cursor set and its original schema without consulting another table.
pub(crate) trait WholeRowServicePort {
    /// Forward an original row directly to the store, including its zero-column multiplicity.
    fn selected(
        &self,
        row: RowNumber,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >;
    /// Append one computed field to a borrowed source row without materializing its prefix.
    fn with_field(
        &self,
        at: RowNumber,
        field: CellKind,
        word: CellWord,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >;
    /// Lend the source prefix and produce each additional field only when the store reads it.
    fn with_fields(
        &self,
        at: RowNumber,
        suffix: ProjectedRow<
            impl ExactSizeIterator<Item = CellKind>,
            impl ExactSizeIterator<Item = CellWord>,
        >,
    ) -> ProjectedRow<
        impl ExactSizeIterator<Item = CellKind>,
        impl ExactSizeIterator<Item = CellWord>,
    >;
}
