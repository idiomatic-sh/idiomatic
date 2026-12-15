//! The `node_fields` concept's interface.

use crate::domain::node::types::{ChildField, Placed};

/// The `node_fields` concept interface.
pub(crate) trait NodeFieldsServicePort {
    /// Place each statement in the module's body in source order.
    fn module_body<'t>(
        &self,
        module: &'t ruff_python_ast::ModModule,
        out: &mut Vec<ChildField<'t>>,
    );

    /// Adds the children of `placed` to `out`, each with the field it fills, in the order they are written. A child the standard gives
    /// no field is left out: the walk gives it none.
    fn child_fields<'t>(&self, placed: Placed<'t>, out: &mut Vec<ChildField<'t>>);
}
