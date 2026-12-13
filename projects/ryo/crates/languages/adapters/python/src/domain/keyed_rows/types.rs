//! Whole-row policies shared by indexed and whole-file requests.

/// Selected once by the provider for both demand modes.
#[derive(Clone, Debug)]
pub(crate) struct SemanticWriters<F, B, P> {
    /// File-wide lexical rows and individual entries.
    pub(crate) lexical: F,
    /// Flow facts and individual entries.
    pub(crate) bindings: B,
    /// Namespace paths shared by both demand modes.
    pub(crate) paths: P,
}
