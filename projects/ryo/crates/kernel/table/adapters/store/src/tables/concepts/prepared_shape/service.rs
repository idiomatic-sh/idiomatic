//! Preparing worker-local shape handles sharing `Shape` by reference count.

use super::types::PreparedShape;
use ryo_table::Shape;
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
