//! The `bases` service: stateless implementation of `BasesServicePort` over document target resolution.
use super::constants::{
    BACKSLASH, CURRENT_SEGMENT, FRAGMENT, IN_DIRECTORY, PARENT_SEGMENT, PATH_DELIMITERS, QUERY,
    SEPARATOR, SLASH,
};
use super::interface::BasesServicePort;
use super::types::{Base, BaseHref, BasePath, LinkTarget, RelativePathShape, Targeting, Whose};
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::PointName;
use ryo_language::author::concepts::targets::interface::TargetsServicePort as Targets;
use ryo_language::author::concepts::targets::types::TargetReach;
use ryo_language::author::concepts::targets::types::WrittenTarget;
use ryo_language::author::types::SourcePath;

/// Resolve document bases and links with their selected policies.
#[derive(Debug)]
pub(super) struct BasesService<I, T, B> {
    /// Provider recorder.
    instruments: I,
    /// Resolve an individual link.
    links: T,
    /// Resolve the base once per document.
    base: B,
}
impl<I: Instruments, T, B> BasesService<I, T, B> {
    /// Retain the selected resolver policies and recorder.
    pub(super) const fn new(instruments: I, links: T, base: B) -> Self {
        Self {
            instruments,
            links,
            base,
        }
    }
}
impl<I: Instruments, T: Targets, B: Targets> BasesServicePort for BasesService<I, T, B> {
    fn resolved<'a>(
        &self,
        at: &Targeting<'_>,
        written: WrittenTarget<'a>,
        whose: Whose,
    ) -> LinkTarget<'a> {
        let written_str = <&str>::from(written.0);
        if written_str.is_empty() || self.links.reach_of(written) == TargetReach::Outside {
            return LinkTarget::Written(written.0);
        }
        let located = match (&at.base, whose) {
            (Base::Absent, _) | (_, Whose::Base) => <&str>::from(at.file),
            (_, Whose::Other) if written_str.starts_with(FRAGMENT) => <&str>::from(at.file),
            (Base::Outside, Whose::Other) => return LinkTarget::Written(written.0),
            (Base::Inside(path), Whose::Other) => path.0.as_str(),
        };
        if !located.contains(SEPARATOR)
            && relative_path_shape(written) == RelativePathShape::Normalized
        {
            return LinkTarget::Written(written.0);
        }
        let target = self
            .links
            .resolve_target(SourcePath::from(located), written);
        LinkTarget::Resolved(target)
    }

    fn based<'a>(&self, file: SourcePath<'a>, href: BaseHref<'_>) -> Targeting<'a> {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BasesService.based)
        )));
        let base = match href {
            BaseHref::Absent => Base::Absent,
            BaseHref::Declared(target) if self.base.reach_of(target) == TargetReach::Outside => {
                Base::Outside
            }
            BaseHref::Declared(target) => {
                // The URL without its query and fragment: they are not part of the directory the base names.
                let raw = <&str>::from(target.0);
                let before_fragment = raw.split_once(FRAGMENT).map_or(raw, |(path, _)| path);
                let path = before_fragment
                    .split_once(QUERY)
                    .map_or(before_fragment, |(path, _)| path);
                if path.is_empty() {
                    // A base that names no path is the document's own address.
                    Base::Absent
                } else {
                    let named = String::from(
                        self.base
                            .resolve_target(file, WrittenTarget(NameText::from(path))),
                    );
                    // A base that ends in a separator is a directory; any other is a file in its directory, which is the base.
                    Base::Inside(BasePath(if path.ends_with(SEPARATOR) || named.is_empty() {
                        format!("{named}{SEPARATOR}{IN_DIRECTORY}")
                    } else {
                        named
                    }))
                }
            }
        };
        let result = Targeting { file, base };
        self.instruments.leave(mark, &[]);
        result
    }
}
/// Classifies whether `written` is a non-empty relative path with no leading `/`, `#`, `.`, `..`,
/// `\`, or `//` segments, so resolving it against a root-level file returns `written` verbatim.
fn relative_path_shape(written: WrittenTarget<'_>) -> RelativePathShape {
    let raw = <&str>::from(written.0);
    if raw.starts_with(FRAGMENT) || raw.starts_with(SEPARATOR) || raw.contains(BACKSLASH) {
        return RelativePathShape::NeedsResolve;
    }
    let split = raw.find(PATH_DELIMITERS).unwrap_or(raw.len());
    let path = raw.get(..split).unwrap_or(raw);
    if path.is_empty() {
        return RelativePathShape::NeedsResolve;
    }
    if path
        .split(SLASH)
        .all(|part| !part.is_empty() && part != CURRENT_SEGMENT && part != PARENT_SEGMENT)
    {
        RelativePathShape::Normalized
    } else {
        RelativePathShape::NeedsResolve
    }
}
