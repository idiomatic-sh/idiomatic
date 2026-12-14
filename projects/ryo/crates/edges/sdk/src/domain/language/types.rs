//! Shared provider worker factories.

/// Factories selected once for the walks and their execution services.
#[derive(Clone)]
pub(crate) struct WorkerFactories<K> {
    /// Shared dictionary factory.
    pub(crate) dictionaries: ryo_language::DictionaryFactory<K>,
    /// Shared tree factory.
    pub(crate) trees: ryo_tree::FileTreeFactory<K>,
}
