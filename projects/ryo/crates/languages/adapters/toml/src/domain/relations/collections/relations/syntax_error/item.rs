//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree.

use crate::domain::file_view::types::TomlWalk;
use ryo_language::{Connection as _, ConnectionService, SyntaxError};

/// The filler of the `syntax_error` relation, which reads its rows from a file's tree.
pub(crate) struct SyntaxErrorItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, walk(TomlWalk<(), I>) |file, words, rows| {
        ConnectionService.syntax_error_rows(file.syntax.table, file.syntax.file, words, rows);
    }
}
