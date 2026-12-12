//! The declaration pass bound to the linked provider.

/// The whole-file declarations pass selected at link time.
#[derive(Clone, Debug)]
pub(crate) struct DeclarationsBuilder<I> {
    /// Kit selected by the provider.
    pub(crate) instruments: I,
}
