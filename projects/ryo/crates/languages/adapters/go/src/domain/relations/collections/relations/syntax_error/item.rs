//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree; of a `go.mod`,
//! what the language says of it as `golang.org/x/mod/modfile` would.

use crate::domain::file_view::types::GoFile;
use crate::domain::relations::interface::ReadDiagnostics;
use ryo_language::{DiagnosticRows as _, SyntaxError};

/// The reader the `walk` use case hands the `syntax_error` relation to, which reads its rows from a file's tree.
pub(crate) struct SyntaxErrorItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, file('f, GoFile<'f, I>) readers(readers: ReadDiagnostics) |file, words, rows| {
        readers.diagnostics().write_diagnostics(file.tree.table, file.tree.file, words, rows);
    }
}
