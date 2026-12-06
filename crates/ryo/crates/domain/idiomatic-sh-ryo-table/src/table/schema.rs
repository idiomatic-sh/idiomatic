//! The shared column declaration for a step.

use super::types::ShapeColumn;
use std::sync::Arc;

/// A shared, ordered list of a table's columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape(Arc<[ShapeColumn]>);

impl From<Vec<ShapeColumn>> for Shape {
    fn from(columns: Vec<ShapeColumn>) -> Self {
        Self(columns.into())
    }
}

/// Borrows the stored columns without cloning their backing allocation.
pub(super) fn stored_columns(shape: &Shape) -> &[ShapeColumn] {
    &shape.0
}
