//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::domain::file_view::types::{FileViews, TomlFile};
use ryo_language::{DiagnosticRows, SyntaxError};

/// The filler of the `syntax_error` relation, which reads its rows from a file's tree.
pub(crate) struct SyntaxErrorItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, file('f, TomlFile<'f, FileViews<I>, I>) readers(diagnostics: DiagnosticRows) |file, words, rows| {
        diagnostics.write_diagnostics(file.syntax.table, file.syntax.file, words, rows);
    }
}
