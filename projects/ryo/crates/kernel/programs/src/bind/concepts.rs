//! Selectable components of [`crate::bind`].

/// Merge prepared bindings, classify step phases, intern crossing keys, and publish entries.
pub mod binding_merge;
/// Classify selected file-phase inputs, tree needs, and ordinary relation sources.
pub mod classification;
