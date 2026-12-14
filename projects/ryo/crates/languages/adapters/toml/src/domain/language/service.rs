//! Native path recognition and file classification.

use super::constants::{EXTENSION, LOCK_FILES};
use ryo_language::walk::interface::LanguageServicePort;
use ryo_language::{Recognition, SourcePath};

/// Whether `path` names a TOML file: one ending in `.toml`, or a lock file written in TOML.
#[must_use = "returns whether the language recognizes the file path"]
fn reads(path: SourcePath<'_>) -> Recognition {
    let raw: &str = path.into();
    let name = raw.rsplit('/').next().unwrap_or(raw);
    if raw.ends_with(EXTENSION) || LOCK_FILES.contains(&name) {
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
