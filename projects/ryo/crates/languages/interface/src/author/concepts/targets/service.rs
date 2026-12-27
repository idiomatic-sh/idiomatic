//! Services implementing `Targets` reach classification and path normalization.
use super::constants::{
    EMPTY, FRAGMENT, HERE, HOST, QUERY, SCHEME_CHARACTERS, SCHEME_END, SEPARATOR, UP,
};
use super::interface::TargetsServicePort;
use super::types::{
    PathPart, ResolvedTarget, ResolvedTargetText, Scheme, TargetReach, WrittenTarget,
};
use crate::author::types::SourcePath;
use instrumentation::{Instruments, PointName};
use ryo_table::table::types::Count;

impl ResolvedTarget {
    /// Creates an empty `ResolvedTarget` with preallocated byte capacity.
    #[inline]
    pub(super) fn with_capacity(capacity: Count) -> Self {
        Self::from(String::with_capacity(usize::from(capacity)))
    }

    /// Appends a path segment or suffix text onto this resolved target.
    #[inline]
    fn push_part(&mut self, part: PathPart<'_>) {
        self.0.0.push_str(part.0);
    }

    /// Appends the canonical `/` path separator onto this resolved target.
    #[inline]
    fn push_separator(&mut self) {
        self.0.0.push(SEPARATOR);
    }

    /// Normalizes `.` and `..` segments in `path`, preserving leading `..` segments that escape the root.
    fn push_normalized(&mut self, path: PathPart<'_>) {
        let mut parts: Vec<&str> = Vec::with_capacity(16_usize);
        for part in path.0.split(SEPARATOR) {
            if part.is_empty() || part == HERE {
                continue;
            }
            if part == UP && parts.last().is_some_and(|last| *last != UP) {
                parts.truncate(parts.len().saturating_sub(1_usize));
            } else {
                parts.push(part);
            }
        }
        for (place, part) in parts.iter().enumerate() {
            if place > 0_usize {
                self.push_separator();
            }
            self.push_part(PathPart(part));
        }
    }
}

/// Records targets operations on the caller's worker.
#[derive(Clone, Debug)]
pub(super) struct TargetsService<I: Instruments> {
    /// The recorder selected at composition.
    instruments: I,
}
impl<I: Instruments> TargetsService<I> {
    /// Bind the recorder for reach classification and path normalization.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> TargetsServicePort for TargetsService<I> {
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
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(TargetsService.resolve_target)
        )));
        let resolved = (|| {
            let located_str = <&str>::from(located);
            let text = <&str>::from(written.0);
            let mut out =
                ResolvedTarget::with_capacity(Count::from(located_str.len() + text.len()));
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
                out.push_normalized(PathPart(from_root));
            } else {
                let directory = directory_of(located).0;
                let mut joined = String::with_capacity(directory.len() + 1_usize + path.len());
                joined.push_str(directory);
                joined.push(SEPARATOR);
                joined.push_str(path);
                out.push_normalized(PathPart(&joined));
            }
            out.push_part(PathPart(rest));
            out
        })();
        self.instruments.leave(start, &[]);
        resolved
    }
}

/// Checks whether `written` opens with an RFC-style ASCII scheme (`alpha *(alpha / digit / + / . / -) :`).
fn scheme_of(written: WrittenTarget<'_>) -> Scheme {
    let Some((scheme, _)) = <&str>::from(written.0).split_once(SCHEME_END) else {
        return Scheme::Absent;
    };
    let [plus, dot, dash] = SCHEME_CHARACTERS;
    let mut characters = scheme.chars();
    if characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && characters
            .all(|each| each.is_ascii_alphanumeric() || each == plus || each == dot || each == dash)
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

impl From<String> for ResolvedTarget {
    #[inline]
    fn from(value: String) -> Self {
        Self(ResolvedTargetText(value))
    }
}
