//! TypeScript parameter rows.
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::name_facts::interface::ParameterRowsServicePort as _;
use ryo_language::Parameter;

/// Reads the `parameter` rows of one TypeScript file from its syntax tree.
pub(super) struct ParameterItem<I, N> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, N> ParameterItem<I, N> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, names: N) -> Self {
        Self { instruments, names }
    }
}

// The engine fills `parameter` from the walked file: every row of the file, once.
ryo_language::fills! {
    ParameterItem<I, N: NameFactsServicePort<Instruments = I>> => Parameter,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        N::ParameterRows::from((&owner.names,rows)).parameter_rows(file, words);
    }
}
