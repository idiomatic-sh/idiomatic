//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::domain::file_view::types::TomlFile;
use crate::domain::relations::interface::ReadFile;
use ryo_language::{DiagnosticRows as _, SyntaxError};

/// The filler of the `syntax_error` relation, which reads its rows from a file's tree.
pub(crate) struct SyntaxErrorItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, file('f, TomlFile<'f, I>) readers(readers: ReadFile) |file, words, rows| {
        readers.diagnostics().write_diagnostics(file.syntax.table, file.syntax.file, words, rows);
    }
}
