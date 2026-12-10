//! The `lookup_path` concept's interface.

use crate::domain::model_flow::types::FlowRead;
use crate::domain::model_view::types::ModelRead;
use ryo_language::{Integer, Position};

/// The `lookup_path` concept interface.
pub(crate) trait LookupPath {
    /// Walks the scopes consulted when resolving `each`, handing each `(scope, depth)` to `step`.
    fn stepped<F>(&self, read: ModelRead<'_>, each: &FlowRead, step: &mut F)
    where
        F: FnMut(Position, Integer);
}
