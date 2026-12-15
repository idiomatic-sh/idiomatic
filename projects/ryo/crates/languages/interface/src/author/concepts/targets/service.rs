//! Services implementing `Targets` reach classification and path normalization.

use super::constants::{
    EMPTY, FRAGMENT, HERE, HOST, QUERY, SCHEME_CHARACTERS, SCHEME_END, SEPARATOR, UP,
};
use super::interface::Targets;
use super::types::{
    PathPart, ResolvedTarget, ResolvedTargetText, Scheme, TargetReach, WrittenTarget,
};
use crate::author::types::SourcePath;
use ryo_table::table::types::Count;

impl ResolvedTarget {
    /// Creates an empty `ResolvedTarget` with preallocated byte capacity.
    #[inline]
    pub(super) fn with_capacity(capacity: Count) -> Self {
        Self::from(String::with_capacity(usize::from(capacity)))
    }

    /// Appends a path segment or suffix text onto this resolved target.
    #[inline]
    pub(super) fn push_part(&mut self, part: PathPart<'_>) {
        let storage: &mut ResolvedTargetText = self.as_mut();
        storage.0.push_str(part.0);
    }

    /// Appends the canonical `/` path separator onto this resolved target.
    #[inline]
    pub(super) fn push_separator(&mut self) {
        let storage: &mut ResolvedTargetText = self.as_mut();
        storage.0.push(SEPARATOR);
    }
}

/// Stateless unit service for `Targets` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct TargetsService;

impl Targets for TargetsService {
    fn reach_of(&self, written: WrittenTarget<'_>) -> TargetReach {
        if scheme_of(written) == Scheme::Present || <&str>::from(written.0).starts_with(HOST) {
            TargetReach::Outside
        } else {
            TargetReach::Inside
        }
    }

    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: WrittenTarget<'_>,
    ) -> ResolvedTarget {
        let located_str = <&str>::from(located);
        let text = <&str>::from(written.0);
        let mut out = ResolvedTarget::with_capacity(Count::from(located_str.len() + text.len()));
        if text.is_empty() || self.reach_of(written) == TargetReach::Outside {
            out.push_part(PathPart(text));
            return out;
        }
        if text.starts_with(FRAGMENT) {
            out.push_part(PathPart(located_str));
            out.push_part(PathPart(text));
            return out;
        }
        let split = text.find([FRAGMENT, QUERY]).unwrap_or(text.len());
        let (path, rest) = text.split_at(split);
        if let Some(from_root) = path.strip_prefix(SEPARATOR) {
            normalize(PathPart(from_root), &mut out);
        } else {
            let directory = directory_of(located).0;
            let mut joined = String::with_capacity(directory.len() + 1_usize + path.len());
            joined.push_str(directory);
            joined.push(SEPARATOR);
            joined.push_str(path);
            normalize(PathPart(&joined), &mut out);
        }
        out.push_part(PathPart(rest));
        out
    }
}

/// Checks whether `written` opens with an RFC-style ASCII scheme (`alpha *(alpha / digit / + / . / -) :`).
fn scheme_of(written: WrittenTarget<'_>) -> Scheme {
    let Some((scheme, _)) = <&str>::from(written.0).split_once(SCHEME_END) else {
        return Scheme::Absent;
    };
    let mut characters = scheme.chars();
    if characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && characters.all(|each| each.is_ascii_alphanumeric() || SCHEME_CHARACTERS.contains(&each))
    {
        Scheme::Present
    } else {
        Scheme::Absent
    }
}

/// Extracts the parent directory slice of `located`, or an empty slice for a root file.
fn directory_of(located: SourcePath<'_>) -> PathPart<'_> {
    PathPart(
        <&str>::from(located)
            .rsplit_once(SEPARATOR)
            .map_or(EMPTY, |(directory, _)| directory),
    )
}

/// Normalizes `.` and `..` segments in `path`, preserving leading `..` segments that escape the root.
fn normalize(path: PathPart<'_>, out: &mut ResolvedTarget) {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.0.split(SEPARATOR) {
        if part.is_empty() || part == HERE {
            continue;
        }
        if part == UP && parts.last().is_some_and(|last| *last != UP) {
            let _popped: Option<&str> = parts.pop();
        } else {
            parts.push(part);
        }
    }
    for (place, part) in parts.iter().enumerate() {
        if place > 0_usize {
            out.push_separator();
        }
        out.push_part(PathPart(part));
    }
}

/// Resolve link targets with the instruments selected by the calling walk.
#[derive(Debug)]
pub struct TargetResolutionService<'i, I: instrumentation::Instruments> {
    /// Selected by the link reader or retained by a worker.
    instruments: std::borrow::Cow<'i, I>,
}

impl<'i, I: instrumentation::Instruments> TargetResolutionService<'i, I> {
    /// Bind target resolution to the caller's instruments.
    #[must_use = "use the bound service to resolve targets"]
    pub const fn new(instruments: &'i I) -> Self {
        Self {
            instruments: std::borrow::Cow::Borrowed(instruments),
        }
    }
}

impl<I: instrumentation::Instruments> TargetResolutionService<'static, I> {
    /// Keep the caller's target resolver on a long-lived reader.
    #[must_use = "use the bound service to resolve targets"]
    pub const fn owned(instruments: I) -> Self {
        Self {
            instruments: std::borrow::Cow::Owned(instruments),
        }
    }
}
impl<I: instrumentation::Instruments> Targets for TargetResolutionService<'_, I> {
    fn reach_of(&self, written: WrittenTarget<'_>) -> TargetReach {
        TargetsService.reach_of(written)
    }

    fn resolve_target(
        &self,
        located: SourcePath<'_>,
        written: WrittenTarget<'_>,
    ) -> ResolvedTarget {
        let start = self
            .instruments
            .enter(instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TargetResolutionService.resolve_target)
            )));
        let resolved = TargetsService.resolve_target(located, written);
        self.instruments.leave(start, &[]);
        resolved
    }
}
