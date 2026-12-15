//! Shared provider worker factories.

/// Factories selected once for the walks and their execution services.
#[derive(Clone)]
pub(crate) struct WorkerFactories<K, Words> {
    /// Shared dictionary factory.
    pub(crate) dictionaries: Words,
    /// Shared tree factory.
    pub(crate) trees: ryo_tree::FileTreeFactory<K>,
}
