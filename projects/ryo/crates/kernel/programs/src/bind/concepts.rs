//! Private sub-concepts of [`crate::bind`].

/// Classify selected file-phase inputs, tree needs, and ordinary relation sources.
pub(super) mod classification;
/// Merge prepared bindings, classify step phases, intern crossing keys, and publish entries.
pub(super) mod merge;
