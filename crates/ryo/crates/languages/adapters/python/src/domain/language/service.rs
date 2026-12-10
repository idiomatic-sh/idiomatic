//! The `language` service: free functions named by verb over the domain's types, with no IO and
//! no ports. It says which files are Python.

use super::constants::EXTENSIONS;

/// Whether `path` names a Python file: a module, a stub or a module run without a console.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn reads(path: ryo_language::SourcePath<'_>) -> ryo_language::Recognition {
    if EXTENSIONS
        .iter()
        .any(|extension| <&str>::from(path).ends_with(extension))
    {
        ryo_language::Recognition::Reads
    } else {
        ryo_language::Recognition::Declines
    }
}

/// Declared Python project inputs belong to the project reader even under explicit source selection.
#[must_use = "returns a value that should be used by the caller"]
pub(crate) fn primary_role(
    path: ryo_language::SourcePath<'_>,
    manifests: &[ryo_language::ManifestName],
) -> ryo_language::PrimaryFileRole {
    ryo_language::Files::primary_role_from_manifests(
        &ryo_language::FilesService,
        path,
        manifests.iter().copied(),
    )
}
