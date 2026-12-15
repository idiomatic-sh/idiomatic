//! Physical column projection over a native input.
use crate::prepare::types::TreeForm;
use crate::run::types::WriterSlot;
use ryo_table::table::schema::{ColumnNumber, Shape};

/// The prepared physical columns of one native relation.
#[derive(Clone, Copy)]
pub(crate) struct Projection<'a> {
    /// Stable place of the projection in the prepared plan.
    pub writer: WriterSlot,
    /// Declared output names, kinds, and their order.
    pub shape: &'a Shape,
    /// Native relation providing the values.
    pub form: TreeForm,
    /// Explicit source ordinals, or implicit leading columns when empty.
    pub columns: &'a [ColumnNumber],
}
