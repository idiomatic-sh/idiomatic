//! TypeScript `directive` rows: the directives of a prologue, by the word between their quotes.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::prologues::interface::DirectiveRowsServicePort as _;
use crate::domain::prologues::interface::ProloguesServicePort;
use ryo_language::Directive;

/// Reads the `directive` rows of one TypeScript file from its syntax tree.
pub(super) struct DirectiveItem<I, P> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound prologues operations.
    prologues: P,
}

impl<I, P> DirectiveItem<I, P> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, prologues: P) -> Self {
        Self {
            instruments,
            prologues,
        }
    }
}

// The engine fills `directive` from the walked file: every row of the file, once.
ryo_language::fills! {
    DirectiveItem<I, P: ProloguesServicePort<Instruments = I>> => Directive,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        P::DirectiveRows::from((&owner.prologues,rows)).directive_rows(file, words);
    }
}
