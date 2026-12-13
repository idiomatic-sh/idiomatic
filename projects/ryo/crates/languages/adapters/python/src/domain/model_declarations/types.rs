//! The declaration pass bound to the linked provider.

/// The whole-file declarations pass selected at link time.
#[derive(Clone, Debug)]
pub(crate) struct DeclarationsBuilder<I, L, C> {
    /// Lexical for the linked worker.
    pub(crate) lexical: L,
    /// Declarations for the linked worker.
    pub(crate) declarations: C,

    /// Kit selected by the provider.
    pub(crate) instruments: I,
}
