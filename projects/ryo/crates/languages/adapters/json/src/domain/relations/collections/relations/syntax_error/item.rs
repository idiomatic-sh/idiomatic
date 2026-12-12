//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the
//! recovered tree.

use crate::domain::file_view::types::JsonWalk;
use ryo_language::{Connection as _, ConnectionService, SyntaxError};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct SyntaxErrorItem<I>(std::marker::PhantomData<I>);

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, walk(JsonWalk<(), I>) |file, words, rows| {
        ConnectionService.syntax_error_rows(file.syntax.table, file.syntax.file, words, rows);
    }
}
