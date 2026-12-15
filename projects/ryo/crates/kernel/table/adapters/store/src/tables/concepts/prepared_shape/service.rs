//! Preparing worker-local shape handles sharing `Shape` by reference count.
use super::interface::PreparedShapeServicePort;
use super::types::PreparedShape;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::table::schema::Shape;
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

/// Intern table shapes for repeated writes.
pub(super) struct PreparedShapeService<I>
where
    I: Instruments,
{
    /// Injected instruments.
    instruments: I,
}
impl<I> PreparedShapeService<I>
where
    I: Instruments,
{
    /// Retain this worker's configured inputs.
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I> PreparedShapeServicePort for PreparedShapeService<I>
where
    I: Instruments,
{
    fn open(&self, shape: &Shape) -> PreparedShape {
        self.instruments
            .measure(StorePoint::TablesPrepare.into(), || {
                PreparedShape::from_shape(shape.clone())
            })
    }
}
