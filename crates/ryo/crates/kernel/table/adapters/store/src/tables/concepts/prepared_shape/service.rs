//! Preparing shapes and recycling per-shape fill spare columns.

use super::types::PreparedShape;
use ryo_table::{CellWord, Shape};
use std::cell::RefCell;

/// Creates a worker-local `PreparedShape` sharing the caller's `Shape` by reference count.
#[must_use = "discarding the prepared shape loses its reusable fill spare"]
pub(crate) fn prepare(shape: &Shape) -> PreparedShape {
    PreparedShape::from_shape(shape.clone())
}

/// Takes any spare fill columns saved from an earlier released fill of this shape.
#[must_use = "discarding taken spare columns drops their retained capacity"]
pub(crate) fn take_spare(prepared: &PreparedShape) -> Vec<Vec<CellWord>> {
    let mut spare = prepared.spare().borrow_mut();
    let mut columns = core::mem::take(&mut *spare);
    for column in &mut columns {
        column.clear();
    }
    columns
}

/// Returns released fill columns back to this shape's spare (outside the size-class pool).
pub(crate) fn return_spare(spare: &RefCell<Vec<Vec<CellWord>>>, mut columns: Vec<Vec<CellWord>>) {
    for column in &mut columns {
        column.clear();
    }
    *spare.borrow_mut() = columns;
}
