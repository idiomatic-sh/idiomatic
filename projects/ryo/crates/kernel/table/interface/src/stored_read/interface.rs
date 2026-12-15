//! The `stored_read` contract.

use crate::table::schema::ColumnNumber;
use crate::table::types::CellKind;
use crate::table::types::CellWord;
use crate::table::types::Count;
use crate::table::types::RowCount;
use crate::table::types::RowNumber;
/// Provides dimensions, column kinds and positional cell reads on worker, packed and answer handles.
pub trait StoredReadServicePort {
    /// Logical width includes the two location columns on an answer.
    fn width(&self) -> Count;
    /// Identifies the encoding at this position.
    fn kind(&self, column: ColumnNumber) -> CellKind;
    /// Counts rows without narrowing their exclusive bound.
    fn rows(&self) -> RowCount;
    /// Reads the named cell in place.
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
}
