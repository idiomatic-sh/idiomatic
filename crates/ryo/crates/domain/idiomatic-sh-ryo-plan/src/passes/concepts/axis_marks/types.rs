//! Data types for downstream column-use analysis in axis marking.

/// Whether any consumer of a step reads a given column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ColumnUse {
    /// At least one consumer reads the column (or the step is emitted).
    Used,
    /// No consumer reads the column.
    Unused,
}
