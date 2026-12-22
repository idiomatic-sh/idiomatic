//! Shared provider worker factories hoisted once per registration bundle.

/// Factories selected once for the walks and their execution services.
#[derive(Clone, Debug)]
pub struct WorkerFactories<Trees, Names> {
    /// Names shared by every language.
    pub(crate) names: Names,
    /// Shared syntax tree factory with hoisted lookup spares.
    pub(crate) trees: Trees,
}
/// Interners and symbol tables shared across providers.
#[derive(Clone, Debug)]
pub struct WorkerNames<Words, Syms> {
    /// Shared dictionary interning factory.
    pub(crate) dictionaries: Words,
    /// Shared symbol table service.
    pub(crate) symbols: Syms,
}
