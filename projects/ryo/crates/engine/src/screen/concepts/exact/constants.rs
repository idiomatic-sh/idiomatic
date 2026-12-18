//! Exact row bounds.
/// Inline columns before heap spill.
pub(super) const INLINE_EXACT_COLUMNS: usize = 16_usize;

/// Inline candidate-word buffer size used before falling back to heap allocation during classification.
pub(super) const INLINE_WORD_CLASSIFY_CAP: usize = 16_usize;

/// Empty placeholder text for inline classifier scratch arrays.
pub(super) const EMPTY_NAME: &str = "";
