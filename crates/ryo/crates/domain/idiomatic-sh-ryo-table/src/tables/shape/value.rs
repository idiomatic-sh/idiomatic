//! The shared column declaration for a step.

use crate::tables::errors::TableError;
use crate::tables::types::{ColumnName, ColumnNumber, NameText, ShapeColumn};
use std::sync::Arc;

/// A shared, ordered list of a table's columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape(Arc<[ShapeColumn]>);

impl From<Vec<ShapeColumn>> for Shape {
    fn from(columns: Vec<ShapeColumn>) -> Self {
        Self(columns.into())
    }
}

impl Shape {
    /// The columns in declaration order.
    #[must_use]
    pub fn columns(&self) -> &[ShapeColumn] {
        &self.0
    }

    /// Finds the ordinal of the first column of this name.
    ///
    /// # Errors
    ///
    /// Returns the requested spelling and shape when the column has no addressable ordinal.
    pub fn column_number(&self, name: NameText<'_>) -> Result<ColumnNumber, TableError> {
        let spelling = <&str>::from(name);
        self.columns()
            .iter()
            .position(|column| column.name.as_ref() == spelling)
            .and_then(|index| u32::try_from(index).ok())
            .map(ColumnNumber::from)
            .ok_or_else(|| TableError::NoSuchColumn {
                name: ColumnName::from(spelling.to_owned()),
                shape: self.clone(),
            })
    }
}
