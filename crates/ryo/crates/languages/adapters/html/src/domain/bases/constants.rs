//! The names of the `bases` concept: the marks of a target.

/// Where a fragment of a target starts.
pub(crate) const FRAGMENT: &str = "#";
/// Where a query of a target starts.
pub(crate) const QUERY: &str = "?";
/// What separates the parts of a path of the run.
pub(crate) const SEPARATOR: &str = "/";
/// The name of the file a base that is a directory stands for: only its directory is read.
pub(crate) const IN_DIRECTORY: &str = "_";
/// Current-directory path segment requiring normalization.
pub(crate) const CURRENT_SEGMENT: &str = ".";
/// Parent-directory path segment requiring normalization.
pub(crate) const PARENT_SEGMENT: &str = "..";
/// Backslash separator requiring normalization.
pub(crate) const BACKSLASH: char = '\\';
/// Delimiters terminating the path portion of a URL.
pub(crate) const PATH_DELIMITERS: [char; 2] = ['#', '?'];
/// Slash character splitting relative path segments.
pub(crate) const SLASH: char = '/';
