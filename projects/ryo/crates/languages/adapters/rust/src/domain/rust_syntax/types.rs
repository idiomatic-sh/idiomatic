//! Typed parts supplied to Rust syntax readers.
/// Measured readers selected for one traversal.
#[derive(Debug, Clone)]
pub(crate) struct SyntaxReaders<P, G, M> {
    /// First token lookup.
    pub(crate) tokens: P,
    /// Grammar numbers and vocabulary.
    pub(crate) grammar: G,
    /// Per-file model and line lookup.
    pub(crate) model: M,
}
