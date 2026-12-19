//! The `fill_writer` contract.

use crate::table::errors::TableError;
use crate::table_fill::interface::TableFillServicePort;
/// Seal the language provider's prepared columns.
pub trait FillWriterServicePort: TableFillServicePort {
    /// Validated table retained by the worker.
    type Validated;
    /// Checks nonempty width and all lengths against the first column before publishing the slot.
    ///
    /// # Errors
    ///
    /// Returns a fill error for a width or column length mismatch.
    fn filled(self) -> Result<Self::Validated, TableError>;
}
