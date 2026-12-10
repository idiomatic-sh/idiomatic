//! Worker-local prepared step shape and its reusable fill columns.

use ryo_table::{CellWord, Shape};
use std::cell::RefCell;
use std::rc::Rc;

/// A step's prepared shape: a clone of the shared `Shape` and its reusable fill spare columns.
/// Not `Send` because the fill spare lives on one worker thread.
#[derive(Debug)]
pub struct PreparedShape {
    /// Cloned shared shape handle for this step.
    pub(super) shape: Shape,
    /// Worker-local reusable fill columns returned on drop.
    pub(super) spare: Rc<RefCell<Vec<Vec<CellWord>>>>,
}
