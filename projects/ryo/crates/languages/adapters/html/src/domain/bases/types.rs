//! The types of the `bases` concept: plain data, public fields and derives, with no constructor and no inherent impl.

use ryo_language::NameText;
use ryo_language::author::concepts::targets::types::{ResolvedTarget, WrittenTarget};
use ryo_language::author::types::SourcePath;

/// The `href` attribute of the document's first `<base>` element, if present.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BaseHref<'a> {
    /// Document declares a `<base href="...">` target.
    Declared(WrittenTarget<'a>),
    /// Document has no `<base href>` element.
    Absent,
}

/// What the targets of a document are resolved against: the file's own path, and the `<base href>` the document names, if it names one.
#[derive(Clone, Debug)]
pub(crate) struct Targeting<'a> {
    /// The file's own path: a fragment alone and the `<base>` element's own `href` are resolved against it.
    pub file: SourcePath<'a>,
    /// The document's base.
    pub base: Base,
}

/// The base a document names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Base {
    /// None: every target is resolved against the file.
    Absent,
    /// A path of the run, in the directory of the base, which relative targets are resolved against.
    Inside(BasePath),
    /// Something outside the run, which every relative target then leaves the run through.
    Outside,
}

/// A path of the run in the directory of the document's base.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BasePath(pub String);

/// Whose target is resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Whose {
    /// The `<base>` element's own `href`: resolved against the file, as the document's base is not yet known.
    Base,
    /// Any other URL of the document.
    Other,
}

/// The original spelling or the owned result of resolving a relative link.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LinkTarget<'a> {
    /// Already normalized or outside this run.
    Written(NameText<'a>),
    /// The selected resolver supplied a new target.
    Resolved(ResolvedTarget),
}

impl<'a> From<&'a LinkTarget<'_>> for NameText<'a> {
    fn from(link: &'a LinkTarget<'_>) -> Self {
        match link {
            LinkTarget::Written(text) => *text,
            LinkTarget::Resolved(target) => Self::from(target.as_ref()),
        }
    }
}

/// Whether a written relative URL is already normalized for a root-level document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RelativePathShape {
    /// No leading `/`, `#`, `\`, `.`, `..`, or empty segments: resolving against a root file returns verbatim.
    Normalized,
    /// Requires path resolution by the selected target policy.
    NeedsResolve,
}
