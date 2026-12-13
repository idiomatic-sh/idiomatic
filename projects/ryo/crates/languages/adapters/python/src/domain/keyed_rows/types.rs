//! Non-semantic projections carried by the same reader as keyed model lookups.

/// Readers that require syntax alone, selected independently at link time.
#[derive(Clone, Debug)]
pub(crate) struct SyntaxReaders<D, L, E> {
    /// Native syntax diagnostics.
    pub(crate) diagnostics: D,
    /// Physical tokens and source locations.
    pub(crate) layout: L,
    /// Embedded string annotations.
    pub(crate) embedded: E,
}
