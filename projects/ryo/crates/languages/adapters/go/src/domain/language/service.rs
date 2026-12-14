//! Native path recognition and file classification.

use super::types::GoFileKind;
use ryo_language::walk::interface::LanguageServicePort;
use ryo_language::{Recognition, SourcePath};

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
        let answer = match GoFileKind::from(path) {
            GoFileKind::Source | GoFileKind::Module => Recognition::Reads,
            GoFileKind::Other => Recognition::Declines,
        };
        self.instruments.leave(start, &[]);
        answer
    }
}
