//! TypeScript `directive` rows: the directives of a prologue, by the word between their quotes.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::prologues::interface::Prologues as _;
use crate::domain::prologues::service::ProloguesService;

/// Reads the `directive` rows of one TypeScript file from its syntax tree.
pub(crate) struct DirectiveItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> DirectiveItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `directive` from the walked file: every row of the file, once.
ryo_language::fills! {
    DirectiveItem<I> => ryo_language::Directive, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        ProloguesService::new(kit).directive_rows(file, words, rows);
    }
}
