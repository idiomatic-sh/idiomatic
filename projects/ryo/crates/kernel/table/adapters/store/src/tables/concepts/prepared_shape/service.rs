//! Preparing worker-local shape handles sharing `Shape` by reference count.

use super::interface::PrepareShape;
use crate::tables::types::StorePoint;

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
}
impl AsRef<Shape> for PreparedShape {
    /// Borrows the canonical shape handle.
    fn as_ref(&self) -> &Shape {
        &self.shape
    }
}

/// Prepare worker-local handles retaining the supplied schema.
#[derive(Debug)]
pub struct ShapeService<I> {
    /// Recorder retained for worker-local schema preparation.
    instruments: I,
}

impl<I> ShapeService<I>
where
    I: instrumentation::Instruments,
{
    /// Bind the recorder when the worker opens.
    #[must_use = "the worker needs this service to perform table operations"]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: instrumentation::Instruments> PrepareShape for ShapeService<I> {
    /// Prepare worker-local handles retaining the supplied schema.
    fn open(&self, shape: &Shape) -> PreparedShape {
        self.instruments
            .measure(StorePoint::TablesPrepare.into(), || {
                PreparedShape::from_shape(shape.clone())
            })
    }
}
