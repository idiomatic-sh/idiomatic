//! Worker inputs selected for the semantic relation reader.
use std::sync::Arc;

/// Services shared by every request for the current worker.
pub(super) struct BindingFactsInputs<M, L, P, T, Voc> {
    /// Lazy semantic builder shared by all the worker’s projections.
    pub view: Arc<M>,
    /// Worker-selected spelling operations.
    pub spelling: Voc,
    /// Read syntax positions and lexical scopes.
    pub lexical: L,
    /// Project lexical rows and source positions.
    pub facts: Arc<P>,
    /// Traverse the namespaces visible to each read.
    pub lookup: Arc<T>,
}
