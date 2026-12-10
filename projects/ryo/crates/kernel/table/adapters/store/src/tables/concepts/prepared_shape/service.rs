//! Preparing shapes and recycling per-shape fill spare columns.

use super::types::PreparedShape;
use ryo_table::{CellWord, Count, Shape};
use std::cell::RefCell;
use std::rc::Rc;

/// Upper bound on cached spare columns per `PreparedShape`.
const MAX_SPARE_COLUMNS: usize = 16;

/// Upper bound on cells retained in a single spare fill column (256 KiB of 8-byte words).
const MAX_SPARE_COLUMN_CAP: usize = 32_768;

impl PreparedShape {
    /// Creates a worker-local prepared shape with an empty fill spare.
    pub(crate) fn from_shape(shape: Shape) -> Self {
        Self {
            shape,
            spare: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Borrows the canonical shape handle.
    pub(crate) fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Borrows the per-shape fill spare cell.
    pub(crate) fn spare(&self) -> &Rc<RefCell<Vec<Vec<CellWord>>>> {
        &self.spare
    }
}

/// Creates a worker-local `PreparedShape` sharing the caller's `Shape` by reference count.
#[must_use = "discarding the prepared shape loses its reusable fill spare"]
pub(crate) fn prepare(shape: &Shape) -> PreparedShape {
    PreparedShape::from_shape(shape.clone())
}

/// Pops up to `width` spare fill columns saved from earlier released fills of this shape.
#[must_use = "discarding taken spare columns drops their retained capacity"]
pub(crate) fn take_spare(prepared: &PreparedShape, width: Count) -> Vec<Vec<CellWord>> {
    let want = usize::from(width);
    let mut spare = prepared.spare().borrow_mut();
    let take = want.min(spare.len());
    let split_at = spare.len().saturating_sub(take);
    let mut columns = spare.split_off(split_at);
    for column in &mut columns {
        column.clear();
    }
    columns
}

/// Appends released fill columns back onto this shape's spare (outside the size-class pool).
pub(crate) fn return_spare(spare: &RefCell<Vec<Vec<CellWord>>>, columns: Vec<Vec<CellWord>>) {
    let mut saved = spare.borrow_mut();
    for mut column in columns {
        if saved.len() >= MAX_SPARE_COLUMNS {
            break;
        }
        if column.capacity() == 0 || column.capacity() > MAX_SPARE_COLUMN_CAP {
            continue;
        }
        column.clear();
        saved.push(column);
    }
}
