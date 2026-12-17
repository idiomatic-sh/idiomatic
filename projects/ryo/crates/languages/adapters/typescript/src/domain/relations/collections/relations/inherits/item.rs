//! TypeScript inherits rows.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::InheritsRowsServicePort as _;
use crate::domain::name_facts::interface::NameFactsServicePort;
use ryo_language::Inherits;

/// Reads the `inherits` rows of one TypeScript file from its syntax tree.
pub(super) struct InheritsItem<I, N> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, N> InheritsItem<I, N> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, names: N) -> Self {
        Self { instruments, names }
    }
}

// The engine fills `inherits` from the walked file: every row of the file, once.
ryo_language::fills! {
    InheritsItem<I, N: NameFactsServicePort<Instruments = I>> => Inherits,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        N::InheritsRows::from((&owner.names,rows)).inherits_rows(file, words);
    }
}
