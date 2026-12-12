//! Bound handles for extracting Rust module facts.

/// Extractor lent to walks that request per-file project notes.
#[derive(Debug)]
pub(crate) struct NoteExtractor<I> {
    /// Instruments selected when linking this provider.
    pub(crate) instruments: I,
}
