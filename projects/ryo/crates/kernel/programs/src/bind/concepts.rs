//! Private sub-concepts of [`crate::bind`].

/// Classify selected file-phase inputs, tree needs, and ordinary relation sources.
pub(crate) mod classification;
/// Merge prepared bindings, classify step phases, intern crossing keys, and publish entries.
pub(crate) mod merge;
