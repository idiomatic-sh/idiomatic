//! Data types for written targets, reach classification, and resolved repository targets.

use super::constants::SEPARATOR;
use ryo_table::{Count, NameText};

/// Borrowed target text written inside a file (path, fragment, query, or URL).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrittenTarget<'a>(pub NameText<'a>);

/// Resolved repository-relative target path, or the original external target text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedTarget(String);

impl ResolvedTarget {
    /// Creates an empty `ResolvedTarget` with preallocated byte capacity.
    #[inline]
    pub(super) fn with_capacity(capacity: Count) -> Self {
        Self(String::with_capacity(usize::from(capacity)))
    }

    /// Appends a path segment or suffix text onto this resolved target.
    #[inline]
    pub(super) fn push_part(&mut self, part: PathPart<'_>) {
        self.0.push_str(part.0);
    }

    /// Appends the canonical `/` path separator onto this resolved target.
    #[inline]
    pub(super) fn push_separator(&mut self) {
        self.0.push(SEPARATOR);
    }
}

impl From<String> for ResolvedTarget {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<ResolvedTarget> for String {
    #[inline]
    fn from(target: ResolvedTarget) -> Self {
        target.0
    }
}

impl AsRef<str> for ResolvedTarget {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Whether a target refers inside the scanned repository or outside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TargetReach {
    /// Refers to a repository path or fragment inside the current file.
    Inside,
    /// Carries an explicit URI scheme or host authority outside the repository.
    Outside,
}

/// Whether a target opens with a valid URI scheme prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scheme {
    /// Target opens with a URI scheme.
    Present,
    /// Target does not open with a URI scheme.
    Absent,
}

/// Borrowed path slice undergoing segment normalization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PathPart<'a>(pub &'a str);
