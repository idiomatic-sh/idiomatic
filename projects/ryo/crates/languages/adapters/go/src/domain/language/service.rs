//! Native path recognition and file classification.
use super::types::GoFileKind;
use ryo_language::walk::interface::LanguageServicePort;
use ryo_language::{Instruments, PointName, Recognition, SourcePath};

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
        let answer = match GoFileKind::from(path) {
            GoFileKind::Source | GoFileKind::Module => Recognition::Reads,
            GoFileKind::Other => Recognition::Declines,
        };
        self.instruments.leave(start, &[]);
        answer
    }
}
