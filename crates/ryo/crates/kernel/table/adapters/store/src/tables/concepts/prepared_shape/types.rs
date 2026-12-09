//! Worker-local prepared step shape and its reusable fill columns.

use ryo_table::{CellWord, Shape};
use std::cell::RefCell;
use std::rc::Rc;

/// Internal storage of a worker-local prepared step shape.
#[derive(Debug)]
pub(super) struct PreparedShapeStorage {
    /// Cloned shared shape handle for this step.
    pub shape: Shape,
    /// Worker-local reusable fill columns returned on drop.
    pub spare: Rc<RefCell<Vec<Vec<CellWord>>>>,
}

/// A step's prepared shape: a clone of the shared `Shape` and its reusable fill spare columns.
/// Not `Send` because the fill spare lives on one worker thread.
#[derive(Debug)]
pub struct PreparedShape(PreparedShapeStorage);

impl From<PreparedShapeStorage> for PreparedShape {
    fn from(storage: PreparedShapeStorage) -> Self {
        Self(storage)
    }
}

impl AsRef<PreparedShapeStorage> for PreparedShape {
    fn as_ref(&self) -> &PreparedShapeStorage {
        &self.0
    }
}
