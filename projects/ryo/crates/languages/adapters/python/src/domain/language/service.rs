//! Native path recognition and file classification.

use super::constants::EXTENSIONS;
use super::types::PythonFileKind;
use ryo_language::walk::interface::LanguageServicePort;
use ryo_language::{Recognition, SourcePath};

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

impl<I: ryo_language::Instruments> LanguageService<I> {
    /// Binds the kit once for all path queries.
    #[must_use = "returns the language service"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> LanguageServicePort for LanguageService<I> {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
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
impl From<SourcePath<'_>> for super::types::PythonSourceKind {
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
