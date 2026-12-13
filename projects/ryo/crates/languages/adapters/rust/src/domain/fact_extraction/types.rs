//! Bound handles for extracting Rust module facts.

/// Extractor lent to walks that request per-file project notes.
#[derive(Debug)]
pub(crate) struct NoteExtractor<I, E, D> {
    /// Read syntax elements from the provider's tree.
    pub(crate) elements: E,
    /// Decode explicit module paths.
    pub(crate) decoded: D,
    /// Instruments selected when linking this provider.
    pub(crate) instruments: I,
}
