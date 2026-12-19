//! Worker inputs selected for the semantic relation reader.
use std::sync::Arc;

/// Services shared by every request for the current worker.
pub(super) struct KeyedRowsInputs<G, P, B, T, F, M> {
    /// Translate parser positions to file positions.
    pub nodes: G,
    /// Project lexical rows and source positions.
    pub facts: Arc<P>,
    /// Project binding reads and shadows.
    pub bindings: Arc<B>,
    /// Traverse the namespaces visible to each read.
    pub lookup: Arc<T>,
    /// Look up file names and their vocabulary.
    pub names: F,
    /// Request the model parts needed for this operation.
    pub view: Arc<M>,
}
