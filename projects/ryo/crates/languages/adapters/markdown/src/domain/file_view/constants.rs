//! Path normalization constants for Markdown link target resolution.

/// Empty directory prefix when a document sits at repository root.
pub(crate) const EMPTY_DIRECTORY: &str = "";

/// Current-directory path segment elided during normalization.
pub(crate) const CURRENT_SEGMENT: &str = ".";

/// Parent-directory path segment popped during normalization.
pub(crate) const PARENT_SEGMENT: &str = "..";
