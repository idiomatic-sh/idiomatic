//! The `syntax_error` relation of the language: every error the parser recovered from, and every token its tokenizer could not
//! read, kept beside the recovered tree.

use crate::domain::file_view::types::CssFile;
use ryo_language::{DiagnosticRows as _, DiagnosticRowsService, SyntaxError};

/// The item the engine's fill of the relation is registered on.
pub(crate) struct SyntaxErrorItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, file('f, CssFile<'f, I>) |file, words, rows, kit| {
        DiagnosticRowsService::new(kit).write_diagnostics(file.syntax.table, file.syntax.file, words, rows);
    }
}
