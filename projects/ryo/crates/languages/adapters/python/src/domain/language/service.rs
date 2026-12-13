//! Native path recognition and file classification.

use super::constants::EXTENSIONS;
use super::interface::LanguageServicePort;
use super::types::PythonFileKind;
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
pub(crate) struct LanguageService<I, F> {
    /// Manifest role classifier.
    files: F,
    /// The provider's measuring kit.
    instruments: I,
}

impl<I: ryo_language::Instruments, F> LanguageService<I, F> {
    /// Binds the kit once for all path queries.
    #[must_use = "returns the language service"]
    pub(crate) const fn new(files: F, instruments: I) -> Self {
        Self { files, instruments }
    }
}

impl<I: ryo_language::Instruments, F: ryo_language::Files> LanguageServicePort
    for LanguageService<I, F>
{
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

    fn primary_role(
        &self,
        path: SourcePath<'_>,
        manifests: &[ryo_language::ManifestName],
    ) -> ryo_language::PrimaryFileRole {
        self.files
            .primary_role_from_manifests(path, manifests.iter().copied())
    }
}
