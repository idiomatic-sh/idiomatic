//! The `bases` service: stateless implementation of `Bases` over document target resolution.

use super::constants::{
    BACKSLASH, CURRENT_SEGMENT, FRAGMENT, IN_DIRECTORY, PARENT_SEGMENT, PATH_DELIMITERS, QUERY,
    SEPARATOR, SLASH,
};
use super::interface::Bases;
use super::types::{Base, BasePath, BaseReader, RelativePathShape, Targeting, UrlBuffer, Whose};
use ryo_language::author::concepts::targets::service::TargetResolutionService;
use ryo_language::{
    NameText, SourcePath, TargetReach, Targets as _, TargetsService, WrittenTarget,
};

/// Stateless unit service implementing `Bases`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BasesService;

impl Bases for BasesService {
    type Reader<I: ryo_language::Instruments> = BaseReader<I>;
    fn reader<I>(&self, instruments: I) -> Self::Reader<I>
    where
        I: ryo_language::Instruments,
    {
        BaseReader { instruments }
    }

    fn resolved<'a>(
        &self,
        at: &Targeting<'_>,
        written: WrittenTarget<'a>,
        whose: Whose,
        scratch: &'a mut UrlBuffer,
    ) -> NameText<'a> {
        let written_str = <&str>::from(written.0);
        if written_str.is_empty() || TargetsService.reach_of(written) == TargetReach::Outside {
            return written.0;
        }
        let located = match (&at.base, whose) {
            (Base::Absent, _) | (_, Whose::Base) => <&str>::from(at.file),
            (_, Whose::Other) if written_str.starts_with(FRAGMENT) => <&str>::from(at.file),
            (Base::Outside, Whose::Other) => return written.0,
            (Base::Inside(path), Whose::Other) => path.0.as_str(),
        };
        if !located.contains(SEPARATOR)
            && relative_path_shape(written) == RelativePathShape::Normalized
        {
            return written.0;
        }
        let target = TargetsService.resolve_target(SourcePath::from(located), written);
        scratch.0.clear();
        scratch.0.push_str(target.as_ref());
        NameText::from(scratch.0.as_str())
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

impl<I: ryo_language::Instruments> super::interface::ReadBase for BaseReader<I> {
    fn based<'a>(&self, file: SourcePath<'a>, href: Option<WrittenTarget<'_>>) -> Targeting<'a> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BaseReader.based)
            )));
        let base = match href {
            None => Base::Absent,
            Some(target) if TargetsService.reach_of(target) == TargetReach::Outside => {
                Base::Outside
            }
            Some(target) => {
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
                        TargetResolutionService::new(&self.instruments)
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
