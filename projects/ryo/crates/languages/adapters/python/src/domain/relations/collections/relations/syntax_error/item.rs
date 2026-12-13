//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::domain::keyed_rows::interface::ReadDiagnostics;
use crate::domain::relations::types::PythonFile;
use ryo_language::DiagnosticRows as _;

/// Reads the `syntax-error` rows of one Python file from its syntax tree.
pub(crate) struct SyntaxErrorItem<I>(core::marker::PhantomData<I>);

// The engine fills `syntax-error` from the walked file: every row of the file, once.
ryo_language::fills! {
    SyntaxErrorItem<I> => ryo_language::SyntaxError, file('f, PythonFile<'f, I>) readers(readers: ReadDiagnostics) |file, words, rows| {
        // One row for each thing the parser and the language said of the file, in the order the walk recorded them.
        readers.diagnostics().write_diagnostics(file.syntax.table, file.syntax.file, words, rows);
    }
}
