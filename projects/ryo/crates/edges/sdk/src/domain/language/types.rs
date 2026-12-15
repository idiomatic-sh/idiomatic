//! Shared provider worker factories.

/// Factories selected once for the walks and their execution services.
#[derive(Clone)]
pub(crate) struct WorkerFactories<Trees, Words> {
    /// Shared dictionary factory.
    pub(crate) dictionaries: Words,
    /// Shared tree factory.
    pub(crate) trees: Trees,
}
