//! Physical column projection over a native input.
use crate::prepare::types::TreeForm;
use crate::run::types::WriterSlot;
use ryo_table::table::schema::{ColumnNumber, Shape};

/// The prepared physical columns of one native relation.
#[derive(Clone, Copy, Debug)]
pub struct Projection<'a> {
    /// Stable place of the projection in the prepared plan.
    pub(crate) writer: WriterSlot,
    /// Declared output names, kinds, and their order.
    pub(crate) shape: &'a Shape,
    /// Native relation providing the values.
    pub(crate) form: TreeForm,
    /// Explicit source ordinals, or implicit leading columns when empty.
    pub(crate) columns: &'a [ColumnNumber],
}

impl AsRef<Shape> for Projection<'_> {
    fn as_ref(&self) -> &Shape {
        self.shape
    }
}
