//! Native path recognition and file classification.
use super::constants::{
    COMMENTED_DOTFILES, COMMENTED_EXTENSION, EXTENSION, MANIFEST_EXTENSION, WORKSPACE_EXTENSION,
};
use super::types::FileName;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;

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
        || COMMENTED_DOTFILES.contains(&FileName::from(path).0)
    {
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
