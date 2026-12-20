//! Plain data types and closed instrumentation vocabularies for the `path_globs` plugin port.
use super::constants::{
    COUNT_GLOBS_IN, COUNT_PATHS_IN, COUNT_SELECTED_OUT, OUTCOME_BAD_GLOB, OUTCOME_OK,
    POINT_PATH_GLOBS_COMPILE, POINT_PATH_GLOBS_PARSE, POINT_PATH_GLOBS_SELECT,
};
use core::fmt::{Display, Formatter, Result as FmtResult};
use core::ops::{Deref, DerefMut};
use core::slice::Iter as SliceIter;
use instrumentation::{CountName, OutcomeName, PointName};
use ryo_language::author::types::FilePath;
use std::vec::IntoIter as VecIntoIter;

/// Strictly sorted, deduplicated repository-relative paths required by
/// [`super::interface::PathGlobsOutboundPort::select`].
///
/// The inner vector is private so unsorted slices cannot bypass canonical sorting:
///
/// ```compile_fail
/// use ryo_query::SortedPaths;
/// let _ = SortedPaths(Vec::new());
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SortedPaths(Vec<FilePath>);

impl From<Vec<FilePath>> for SortedPaths {
    fn from(mut paths: Vec<FilePath>) -> Self {
        paths.sort();
        paths.dedup();
        Self(paths)
    }
}

impl AsRef<[FilePath]> for SortedPaths {
    #[inline]
    fn as_ref(&self) -> &[FilePath] {
        self.0.as_slice()
    }
}

impl From<SortedPaths> for Vec<FilePath> {
    #[inline]
    fn from(value: SortedPaths) -> Self {
        value.0
    }
}

/// Zero-based index into a sorted path slice returned by [`super::interface::PathGlobsOutboundPort::select`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GlobPathOrdinal(pub u32);

impl From<u32> for GlobPathOrdinal {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<GlobPathOrdinal> for u32 {
    #[inline]
    fn from(value: GlobPathOrdinal) -> Self {
        value.0
    }
}

impl From<GlobPathOrdinal> for usize {
    #[inline]
    fn from(value: GlobPathOrdinal) -> Self {
        usize::try_from(value.0).unwrap_or(usize::MAX)
    }
}

/// Ascending [`GlobPathOrdinal`] buffer populated by [`super::interface::PathGlobsOutboundPort::select`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SelectedGlobPaths(pub Vec<GlobPathOrdinal>);

impl Deref for SelectedGlobPaths {
    type Target = Vec<GlobPathOrdinal>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for SelectedGlobPaths {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<GlobPathOrdinal>> for SelectedGlobPaths {
    fn from(value: Vec<GlobPathOrdinal>) -> Self {
        Self(value)
    }
}

impl From<SelectedGlobPaths> for Vec<GlobPathOrdinal> {
    fn from(value: SelectedGlobPaths) -> Self {
        value.0
    }
}

impl FromIterator<GlobPathOrdinal> for SelectedGlobPaths {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = GlobPathOrdinal>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for SelectedGlobPaths {
    type Item = GlobPathOrdinal;
    type IntoIter = VecIntoIter<GlobPathOrdinal>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a SelectedGlobPaths {
    type Item = &'a GlobPathOrdinal;
    type IntoIter = SliceIter<'a, GlobPathOrdinal>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl PartialEq<Vec<GlobPathOrdinal>> for SelectedGlobPaths {
    fn eq(&self, other: &Vec<GlobPathOrdinal>) -> bool {
        self.0 == *other
    }
}

/// Unvalidated glob pattern text supplied by a caller before conversion via `TryFrom<GlobSchema>`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GlobSchema(pub String);

impl From<String> for GlobSchema {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<GlobSchema> for String {
    #[inline]
    fn from(value: GlobSchema) -> Self {
        value.0
    }
}

impl AsRef<str> for GlobSchema {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for GlobSchema {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Validated opaque path glob pattern, constructible only through [`TryFrom<GlobSchema>`].
///
/// The inner text is intentionally private so unvalidated glob strings cannot bypass schema
/// validation:
///
/// ```compile_fail
/// use ryo_query::Glob;
/// let _ = Glob(String::from("[unclosed"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Glob(pub(crate) String);

impl AsRef<str> for Glob {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl From<Glob> for String {
    #[inline]
    fn from(value: Glob) -> Self {
        value.0
    }
}

impl Display for Glob {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Diagnostic text describing why a glob pattern was refused.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct GlobRefusal(pub String);

impl From<String> for GlobRefusal {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<GlobRefusal> for String {
    #[inline]
    fn from(value: GlobRefusal) -> Self {
        value.0
    }
}

impl AsRef<str> for GlobRefusal {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for GlobRefusal {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Ordered list of file ordinals selected by a glob filter evaluation.
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SelectedFiles(pub Vec<GlobPathOrdinal>);

/// Reusable set of selected file ordinals retained for a rule or request selection.
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SelectionSet(pub Vec<GlobPathOrdinal>);

/// Closed vocabulary of `path_globs` measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PathGlobsPoint {
    /// `path_globs.compile`.
    Compile,
    /// `path_globs.parse`.
    Parse,
    /// `path_globs.select`.
    Select,
}

impl From<PathGlobsPoint> for PointName {
    fn from(value: PathGlobsPoint) -> Self {
        match value {
            PathGlobsPoint::Compile => {
                const { instrumentation::point_literal(POINT_PATH_GLOBS_COMPILE) }
            }
            PathGlobsPoint::Parse => {
                const { instrumentation::point_literal(POINT_PATH_GLOBS_PARSE) }
            }
            PathGlobsPoint::Select => {
                const { instrumentation::point_literal(POINT_PATH_GLOBS_SELECT) }
            }
        }
    }
}

/// Closed vocabulary of `path_globs` measurement count names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PathGlobsCount {
    /// Globs supplied to `compile`.
    GlobsIn,
    /// Paths scanned by `select`.
    PathsIn,
    /// Selected ordinals emitted by `select`.
    SelectedOut,
}

impl From<PathGlobsCount> for CountName {
    fn from(value: PathGlobsCount) -> Self {
        match value {
            PathGlobsCount::GlobsIn => const { instrumentation::count_literal(COUNT_GLOBS_IN) },
            PathGlobsCount::PathsIn => const { instrumentation::count_literal(COUNT_PATHS_IN) },
            PathGlobsCount::SelectedOut => {
                const { instrumentation::count_literal(COUNT_SELECTED_OUT) }
            }
        }
    }
}

/// Closed vocabulary of `path_globs` outcomes mapped to `instrumentation::OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum PathGlobsOutcome {
    /// Glob parsed or compiled cleanly.
    Ok,
    /// Glob pattern was malformed.
    BadGlob,
}

impl From<PathGlobsOutcome> for OutcomeName {
    fn from(value: PathGlobsOutcome) -> Self {
        match value {
            PathGlobsOutcome::Ok => const { instrumentation::outcome_literal(OUTCOME_OK) },
            PathGlobsOutcome::BadGlob => {
                const { instrumentation::outcome_literal(OUTCOME_BAD_GLOB) }
            }
        }
    }
}
