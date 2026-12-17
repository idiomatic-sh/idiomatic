//! Native path recognition and file classification.
use super::constants::EXTENSIONS;
use super::types::{PythonFileKind, PythonSourceKind};
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;

impl From<SourcePath<'_>> for PythonFileKind {
    fn from(path: SourcePath<'_>) -> Self {
        if EXTENSIONS
            .iter()
            .any(|extension| <&str>::from(path).ends_with(extension))
        {
            Self::Source
        } else {
            Self::Other
        }
    }
}

/// Whether `path` names a Python file: a module, a stub or a module run without a console.
#[must_use = "returns a value that should be used by the caller"]
fn reads(path: SourcePath<'_>) -> Recognition {
    if PythonFileKind::from(path) == PythonFileKind::Source {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}

/// Native file classification measured by the kit bound when linking the provider.
#[derive(Debug)]
pub(super) struct LanguageService<I> {
    /// The provider's measuring kit.
    instruments: I,
}

impl<I: Instruments> LanguageService<I> {
    /// Binds the kit once for all path queries.
    #[must_use = "returns the language service"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> LanguageServicePort for LanguageService<I> {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LanguageService.recognizes)
        )));
        let answer = reads(path);
        self.instruments.leave(start, &[]);
        answer
    }
}

/// Select stubs by a non-empty stem with the exact lowercase extension.
impl From<SourcePath<'_>> for PythonSourceKind {
    fn from(path: SourcePath<'_>) -> Self {
        let name = <&str>::from(path)
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default();
        if name.rsplit_once('.').is_some_and(|(stem, extension)| {
            !stem.is_empty() && extension == super::constants::STUB_EXTENSION
        }) {
            Self::Stub
        } else {
            Self::Python
        }
    }
}
