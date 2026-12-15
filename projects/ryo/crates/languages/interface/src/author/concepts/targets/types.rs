//! Data types for written targets, reach classification, and resolved repository targets.

use ryo_table::table::types::NameText;

/// Borrowed target text written inside a file (path, fragment, query, or URL).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrittenTarget<'a>(pub NameText<'a>);

/// Internal owned string storage backing `ResolvedTarget`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ResolvedTargetText(pub String);

/// Resolved repository-relative target path, or the original external target text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedTarget(ResolvedTargetText);

impl AsMut<ResolvedTargetText> for ResolvedTarget {
    #[inline]
    fn as_mut(&mut self) -> &mut ResolvedTargetText {
        &mut self.0
    }
}

impl From<String> for ResolvedTarget {
    #[inline]
    fn from(value: String) -> Self {
        Self(ResolvedTargetText(value))
    }
}

impl From<ResolvedTarget> for String {
    #[inline]
    fn from(target: ResolvedTarget) -> Self {
        target.0.0
    }
}

impl AsRef<str> for ResolvedTarget {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0.0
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
