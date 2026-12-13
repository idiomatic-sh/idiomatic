//! Native HTML tokenizer and tree-construction diagnostics, retained beside the recovered DOM.

use crate::domain::file_view::types::HtmlFile;
use crate::domain::relations::interface::ReadFile;
use ryo_language::{DiagnosticRows as _, SyntaxError};

/// The item the engine's fill of the `syntax_error` relation is registered on.
pub(crate) struct SyntaxErrorItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    SyntaxErrorItem<I> => SyntaxError, file('f, HtmlFile<'f, I>)
    readers(readers: ReadFile) |file, words, rows| {
        readers.diagnostics().write_diagnostics(file.tree, file.file, words, rows);
    }
}
