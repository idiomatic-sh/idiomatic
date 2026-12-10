//! The `syntax_error` relation of the language: every diagnostic of the parser, kept beside the recovered tree; of a `go.mod`,
//! what the language says of it as `golang.org/x/mod/modfile` would.

use crate::domain::file_view::types::GoWalk;
use ryo_language::{Connection as _, ConnectionService, SyntaxError};

/// The reader the `walk` use case hands the `syntax_error` relation to, which reads its rows from a file's tree.
pub(crate) struct SyntaxErrorItem;

ryo_language::fills! {
    SyntaxErrorItem => SyntaxError, walk(GoWalk) |file, words, rows| {
        ConnectionService.syntax_error_rows(file.tree.table, file.tree.file, words, rows);
    }
}
