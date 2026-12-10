//! Native HTML tokenizer and tree-construction diagnostics, retained beside the recovered DOM.

use crate::domain::file_view::types::HtmlWalk;
use ryo_language::{Connection as _, ConnectionService, SyntaxError};

/// The item the engine's fill of the `syntax_error` relation is registered on.
pub(crate) struct SyntaxErrorItem;

ryo_language::fills! {
    SyntaxErrorItem => SyntaxError, walk(HtmlWalk) |file, words, rows| {
        ConnectionService.syntax_error_rows(file.tree, file.file, words, rows);
    }
}
