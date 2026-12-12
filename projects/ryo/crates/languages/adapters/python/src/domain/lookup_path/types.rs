//! Scopes visited when a complete file is requested.

/// Writes one batch with the worker's instruments.
#[derive(Debug)]
pub(crate) struct PathWriter<'i, I> {
    /// Kit selected when linking the provider.
    pub(crate) instruments: &'i I,
}
