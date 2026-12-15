//! Invalid names in bound observation declarations.

use crate::check::types::ObservationBindingName;
use ryo_table::table::types::ColumnName;

/// Why an input cannot join the query source namespace.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ObservationInputsError {
    /// An input has no usable name.
    #[error("an observation input name is blank")]
    BlankName,
    /// An input repeats or replaces a visible source.
    #[error(
        "observation input `{}` repeats or shadows an existing source",
        crate::program::service::spelling(name)
    )]
    SourceCollision {
        /// The conflicting input name.
        name: ObservationBindingName,
    },
    /// Columns must have distinct nonblank names within their input.
    #[error("observation input `{}` has a blank or repeated column `{}`", crate::program::service::spelling(input), column.as_ref())]
    Column {
        /// The input owning the invalid column.
        input: ObservationBindingName,
        /// The blank or repeated column.
        column: ColumnName,
    },
}
