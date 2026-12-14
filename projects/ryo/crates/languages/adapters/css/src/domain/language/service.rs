//! Native path recognition and file classification.

use super::constants::EXTENSION;
use ryo_language::walk::interface::LanguageServicePort;
use ryo_language::{Recognition, SourcePath};

/// Whether `path` names a CSS file: one ending in `.css`, in any case.
#[must_use = "discarding the returned value drops computed data"]
fn reads(path: SourcePath<'_>) -> Recognition {
    let raw: &str = path.into();
    let ending = raw
        .len()
        .checked_sub(EXTENSION.len())
        .and_then(|from| raw.get(from..));
    if ending.is_some_and(|suffix| suffix.eq_ignore_ascii_case(EXTENSION)) {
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
