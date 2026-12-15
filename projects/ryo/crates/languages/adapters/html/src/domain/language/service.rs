//! Native path recognition and file classification.
use super::constants::{EXTENSION, SHORT_EXTENSION};
use ryo_language::walk::interface::LanguageServicePort;
use ryo_language::{Instruments, PointName, Recognition, SourcePath};

/// Whether `path` names a html file: one ending in `.html` or `.htm`.
#[must_use = "returns whether this path is recognized as an HTML document"]
fn reads(path: SourcePath<'_>) -> Recognition {
    let raw = <&str>::from(path);
    if raw.ends_with(EXTENSION) || raw.ends_with(SHORT_EXTENSION) {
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
