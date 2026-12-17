//! Native path recognition and file classification.
use super::constants::EXTENSION;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::Recognition;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;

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
