//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the
//! recovered tree.

use crate::domain::file_view::types::JsonFile;
use crate::domain::relations::interface::ReadFile;
use ryo_language::{DiagnosticRows as _, SyntaxError};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct SyntaxErrorItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, file('f, JsonFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        readers.diagnostics().write_diagnostics(file.syntax.table, file.syntax.file, words, rows);
    }
}
