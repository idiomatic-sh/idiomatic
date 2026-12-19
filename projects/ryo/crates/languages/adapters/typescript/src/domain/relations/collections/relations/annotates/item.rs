//! TypeScript annotates rows.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::AnnotatesRowsServicePort as _;
use crate::domain::name_facts::interface::NameFactsServicePort;
use ryo_language::Annotates;

/// Reads the `annotates` rows of one TypeScript file from its syntax tree.
pub(super) struct AnnotatesItem<I, N> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, N> AnnotatesItem<I, N> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, names: N) -> Self {
        Self { instruments, names }
    }
}

// The engine fills `annotates` from the walked file: every row of the file, once.
ryo_language::fills! {
    AnnotatesItem<I, N: NameFactsServicePort<Instruments = I>> => Annotates,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        N::AnnotatesRows::from((&owner.names,rows)).annotates_rows(file, words);
    }
}
