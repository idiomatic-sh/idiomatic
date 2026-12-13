//! The parser's diagnostics, including malformed UTF-8, recovered syntax, and lazily computed
//! `oxc_semantic` early errors.

use crate::domain::file_view::interface::WriteDiagnostics as _;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::relations::interface::ReadDiagnostics;

/// Reads the `syntax-error` rows of one TypeScript file from its syntax tree and lazy semantics.
pub(crate) struct SyntaxErrorItem<I>(core::marker::PhantomData<I>);

// The engine fills `syntax-error` from the walked file: parser diagnostics plus semantic early errors.
ryo_language::fills! {
    SyntaxErrorItem<I> => ryo_language::SyntaxError, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReadDiagnostics) |file, words, rows| {
        readers.diagnostics().syntax_error_rows(file, words, rows);
    }
}
