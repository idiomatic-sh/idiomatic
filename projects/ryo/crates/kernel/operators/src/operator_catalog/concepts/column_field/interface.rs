//! Pair a planned name with a resolved physical kind.
use ryo_table::{CellKind, ShapeColumn};

/// Pair a planned name with a resolved physical kind.
pub(crate) trait ColumnField {
    /// Attach a planned column name to its resolved kind.
    fn field(&self, kind: CellKind) -> ShapeColumn;
}
