//! The parser's diagnostics, including malformed UTF-8, recovered syntax, and lazily computed
//! `oxc_semantic` early errors.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::interface::SyntaxErrorRowsServicePort as _;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::SyntaxError;

/// Reads the `syntax-error` rows of one TypeScript file from its syntax tree and lazy semantics.
pub(super) struct SyntaxErrorItem<I, V> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
}

impl<I, V> SyntaxErrorItem<I, V> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V) -> Self {
        Self { instruments, views }
    }
}

// The engine fills `syntax-error` from the walked file: parser diagnostics plus semantic early errors.
ryo_language::fills! {
    SyntaxErrorItem<I, V: FileViewServicePort<Instruments = I>> => SyntaxError,
    file<'f>(TypeScriptFile<'f>) |file, words, rows, _kit, owner| {
        V::SyntaxErrorRows::from((&owner.views,rows)).syntax_error_rows(file, words);
    }
}
