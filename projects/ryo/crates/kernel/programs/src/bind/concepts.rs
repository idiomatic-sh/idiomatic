//! Private sub-concepts of [`crate::bind`].

/// Merge prepared bindings, classify step phases, intern crossing keys, and publish entries.
pub(crate) mod binding_merge;
/// Classify selected file-phase inputs, tree needs, and ordinary relation sources.
pub(crate) mod classification;
