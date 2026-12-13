//! Native path recognition and file classification.

use super::constants::{
    COMMENTED_DOTFILES, COMMENTED_EXTENSION, COMMENTED_PREFIXES, EXTENSION, MANIFEST_EXTENSION,
    WORKSPACE_EXTENSION,
};
use super::interface::LanguageServicePort;
use crate::domain::syntax::types::{Dialect, SourceSlice};
use ryo_language::{Recognition, SourcePath};

/// The name of the file a path ends with.
fn file_name(path: SourcePath<'_>) -> SourceSlice<'_> {
    let raw = <&str>::from(path);
    SourceSlice(raw.rsplit('/').next().unwrap_or(raw))
}

/// Whether `path` names a json file: one ending in `.json`, `.jsonc`, `.code-workspace` or `.webmanifest`, or one of the
/// configurations named without an extension (`.babelrc`, `.eslintrc`, `.swcrc`).
#[must_use = "returns whether JSON recognizes the file path"]
fn reads(path: SourcePath<'_>) -> Recognition {
    let raw = <&str>::from(path);
    if [
        EXTENSION,
        COMMENTED_EXTENSION,
        WORKSPACE_EXTENSION,
        MANIFEST_EXTENSION,
    ]
    .iter()
    .any(|ending| raw.ends_with(ending))
        || COMMENTED_DOTFILES.contains(&file_name(path).0)
    {
        Recognition::Reads
    } else {
        Recognition::Declines
    }
}

/// Native file classification measured by the kit bound when linking the provider.
#[derive(Debug)]
pub(crate) struct LanguageService<I> {
    /// The provider's measuring kit.
    instruments: I,
}

impl<I: ryo_language::Instruments> LanguageService<I> {
    /// Binds the kit once for all path queries.
    #[must_use = "returns the language service"]
    pub(crate) const fn new(instruments: I) -> Self {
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

    fn dialect(&self, path: SourcePath<'_>) -> Dialect {
        let raw = <&str>::from(path);
        let name = file_name(path);
        let extended = name.0.ends_with(EXTENSION)
            && COMMENTED_PREFIXES
                .iter()
                .any(|prefix| name.0.starts_with(prefix));
        if raw.ends_with(COMMENTED_EXTENSION)
            || raw.ends_with(WORKSPACE_EXTENSION)
            || COMMENTED_DOTFILES.contains(&name.0)
            || extended
        {
            Dialect::Jsonc
        } else {
            Dialect::Strict
        }
    }
}
