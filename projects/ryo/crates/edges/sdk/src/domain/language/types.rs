//! Shared provider worker factories hoisted once per registration bundle.

/// Factories selected once for the walks and their execution services.
#[derive(Clone)]
pub(crate) struct WorkerFactories<Trees, Words, Syms> {
    /// Shared dictionary interning factory.
    pub(crate) dictionaries: Words,
    /// Shared syntax tree factory with hoisted lookup spares.
    pub(crate) trees: Trees,
    /// Shared symbol table service.
    pub(crate) symbols: Syms,
}
