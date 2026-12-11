//! Preparing shapes and routing fill column reclamation through the bounded `ColumnPool`.

use super::types::PreparedShape;
use crate::column_pool::interface::ColumnPool;
use crate::column_pool::types::PoolColumns;
use crate::tables::constants::MAX_SPARE_COLUMN_CAP;
use ryo_table::{CellWord, Count, RowCount, Shape};
use std::marker::PhantomData;

impl PreparedShape {
    /// Creates a worker-local prepared shape sharing the caller's `Shape`.
    pub(crate) fn from_shape(shape: Shape) -> Self {
        Self {
            shape,
            _not_send: PhantomData,
        }
    }

    /// Borrows the canonical shape handle.
    pub(crate) fn shape(&self) -> &Shape {
        &self.shape
    }
}

/// Creates a worker-local `PreparedShape` sharing the caller's `Shape` by reference count.
#[must_use = "discarding the prepared shape loses its schema handle"]
pub(crate) fn prepare(shape: &Shape) -> PreparedShape {
    PreparedShape::from_shape(shape.clone())
}

/// Acquires up to `width` reusable columns from the worker's bounded `ColumnPool` for a fill.
#[must_use = "discarding taken fill columns drops their retained capacity"]
pub(crate) fn take_fill_columns<P: ColumnPool>(pool: &P, width: Count) -> Vec<Vec<CellWord>> {
    let mut columns = pool.list(width);
    if usize::from(width) > 0 {
        pool.take(RowCount::from(0), width, &mut columns);
    }
    columns.into_vec()
}

/// Returns released fill columns through the worker's bounded `ColumnPool`, dropping zero-capacity
/// and giant outlier columns (`capacity > MAX_SPARE_COLUMN_CAP`) directly back to the allocator.
pub(crate) fn return_fill_columns<P: ColumnPool>(pool: &P, mut columns: Vec<Vec<CellWord>>) {
    columns.retain(|column| {
        let cap = column.capacity();
        cap > 0 && cap <= MAX_SPARE_COLUMN_CAP
    });
    if columns.is_empty() {
        return;
    }
    pool.give(PoolColumns::from_vec(columns));
}
