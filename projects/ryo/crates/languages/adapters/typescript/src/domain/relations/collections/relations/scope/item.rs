//! TypeScript scope rows from its standard syntax tree.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::ScopeRowsServicePort as _;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::Scope;

/// Reads the `scope` rows of one TypeScript file from its syntax tree.
pub(super) struct ScopeItem<I, L> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound scopes operations.
    scopes: L,
}

impl<I, L> ScopeItem<I, L> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, scopes: L) -> Self {
        Self {
            instruments,
            scopes,
        }
    }
}

// The engine fills `scope` from the walked file: every row of the file, once.
ryo_language::fills! {
    ScopeItem<I, L: ScopesServicePort<Instruments = I>> => Scope,
    file<'f>(TypeScriptFile<'f>) |file, _words, rows, _kit, owner| {
        L::ScopeRows::from((&owner.scopes,rows)).scope_rows(file);
    }
}
