//! The parser's diagnostics, including malformed UTF-8 and recovered syntax.

use crate::domain::file_view::types::TypeScriptWalk;
use ryo_language::{Connection as _, ConnectionService};

/// Reads the `syntax-error` rows of one TypeScript file from its syntax tree.
pub(crate) struct SyntaxErrorItem;

// The engine fills `syntax-error` from the walked file: every diagnostic the parser reported, once.
ryo_language::fills! {
    SyntaxErrorItem => ryo_language::SyntaxError, walk(TypeScriptWalk) |file, words, rows| {
        ConnectionService.syntax_error_rows(file.table, file.file, words, rows);
    }
}
