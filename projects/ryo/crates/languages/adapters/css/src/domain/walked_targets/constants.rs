//! Constants for the `walked_targets` concept.

/// The CSS at-keyword introducing a namespace declaration, whose `url()` is not a stylesheet reference.
pub(crate) const NAMESPACE: &str = "@namespace";

/// Current-directory path segment skipped during normalization.
pub(super) const DOT: &str = ".";

/// Parent-directory path segment collapsed during normalization.
pub(super) const PARENT: &str = "..";

/// Empty directory fallback when a stylesheet path has no parent directory.
pub(super) const EMPTY_DIR: &str = "";
