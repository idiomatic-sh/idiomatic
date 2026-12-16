//! Resolve graph columns and preserve the supplied key order for alternate readers.
use super::types::GraphKeys;
use crate::kernels::concepts::columns::schema::BoundCursors;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::ColumnName;

/// A graph endpoint or partition column resolved against the source shape.
pub(super) struct GraphColumn(ColumnNumber);

impl TryFrom<(&Shape, &ColumnName)> for GraphColumn {
    type Error = TableError;

    fn try_from((shape, name): (&Shape, &ColumnName)) -> Result<Self, Self::Error> {
        ColumnNumber::try_from((shape, name.as_ref().into()))
            .map(Self)
            .map_err(|_missing| TableError::NoSuchColumn {
                name: name.clone(),
                shape: shape.clone(),
            })
    }
}

impl From<GraphColumn> for ColumnNumber {
    fn from(column: GraphColumn) -> Self {
        column.0
    }
}

impl<C> AsRef<[C]> for GraphKeys<C> {
    fn as_ref(&self) -> &[C] {
        self.0.as_ref()
    }
}

impl<C> From<Vec<C>> for GraphKeys<C> {
    fn from(keys: Vec<C>) -> Self {
        Self(BoundCursors::Wide(keys))
    }
}
