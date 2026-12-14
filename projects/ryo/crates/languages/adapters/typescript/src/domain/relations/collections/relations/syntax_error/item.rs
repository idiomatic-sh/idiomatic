//! The parser's diagnostics, including malformed UTF-8, recovered syntax, and lazily computed
//! `oxc_semantic` early errors.

use crate::domain::file_view::interface::{FileView as _, WriteDiagnostics as _};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;

/// Reads the `syntax-error` rows of one TypeScript file from its syntax tree and lazy semantics.
pub(crate) struct SyntaxErrorItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> SyntaxErrorItem<I> {
    /// Bind the reader at worker construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `syntax-error` from the walked file: parser diagnostics plus semantic early errors.
ryo_language::fills! {
    SyntaxErrorItem<I> => ryo_language::SyntaxError, file<'f>(TypeScriptFile<'f, I>) |file, words, rows, kit| {
        FileViewService.diagnostics(kit).syntax_error_rows(file, words, rows);
    }
}
