//! Worker inputs selected for lookup traversal.
use std::sync::Arc;

/// Services shared by every request for the current worker.
pub(super) struct LookupPathInputs<L, P, D, A, Voc> {
    /// Worker-selected spelling operations.
    pub spelling: Voc,
    /// Read syntax positions and lexical scopes.
    pub lexical: L,
    /// Project lexical rows and source positions.
    pub facts: Arc<P>,
    /// Read global and nonlocal redirections.
    pub declarations: D,
    /// Match type parameters to their definitions.
    pub definitions: A,
}
