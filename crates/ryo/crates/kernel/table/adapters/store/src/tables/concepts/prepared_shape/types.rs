//! Worker-local prepared step shape and its reusable fill columns.

use ryo_table::{CellWord, Shape};
use std::cell::RefCell;
use std::rc::Rc;

/// A step's prepared shape: a clone of the shared `Shape` and its reusable fill spare columns.
/// Not `Send` because the fill spare lives on one worker thread.
#[derive(Debug)]
pub struct PreparedShape {
    /// Cloned shared shape handle for this step.
    shape: Shape,
    /// Worker-local reusable fill columns returned on drop.
    spare: Rc<RefCell<Vec<Vec<CellWord>>>>,
}

impl PreparedShape {
    /// Creates a worker-local prepared shape with an empty fill spare.
    pub(crate) fn from_shape(shape: Shape) -> Self {
        Self {
            shape,
            spare: Rc::new(RefCell::new(Vec::new())),
        }
    }

    /// Borrows the canonical shape handle.
    pub(crate) const fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Borrows the per-shape fill spare cell.
    pub(crate) const fn spare(&self) -> &Rc<RefCell<Vec<Vec<CellWord>>>> {
        &self.spare
    }
}
