//! TypeScript function rows from its standard syntax tree.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::FunctionRowsServicePort as _;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::Function;

/// Reads the `function` rows of one TypeScript file from its syntax tree.
pub(super) struct FunctionItem<I, L> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound scopes operations.
    scopes: L,
}

impl<I, L> FunctionItem<I, L> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, scopes: L) -> Self {
        Self {
            instruments,
            scopes,
        }
    }
}

// The engine fills `function` from the walked file: every row of the file, once.
ryo_language::fills! {
    FunctionItem<I, L: ScopesServicePort<Instruments = I>> => Function,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        L::FunctionRows::from((&owner.scopes,rows)).function_rows(file, words);
    }
}
