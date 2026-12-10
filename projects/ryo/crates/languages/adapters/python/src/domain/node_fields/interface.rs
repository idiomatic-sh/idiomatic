//! The `node_fields` concept's interface.

use crate::domain::node::types::{ChildField, Placed};

/// The `node_fields` concept interface.
pub(crate) trait NodeFields {
    /// Adds the children of `placed` to `out`, each with the field it fills, in the order they are written. A child the standard gives
    /// no field is left out: the walk gives it none.
    fn child_fields<'t>(&self, placed: Placed<'t>, out: &mut Vec<ChildField<'t>>);
}
