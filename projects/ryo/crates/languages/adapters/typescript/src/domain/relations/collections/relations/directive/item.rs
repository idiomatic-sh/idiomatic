//! TypeScript `directive` rows: the directives of a prologue, by the word between their quotes.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::prologues::interface::Prologues as _;
use crate::domain::relations::interface::ReadPrologues;

/// Reads the `directive` rows of one TypeScript file from its syntax tree.
pub(crate) struct DirectiveItem<I>(core::marker::PhantomData<I>);

// The engine fills `directive` from the walked file: every row of the file, once.
ryo_language::fills! {
    DirectiveItem<I> => ryo_language::Directive, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReadPrologues) |file, words, rows| {
        readers.prologues().directive_rows(file, words, rows);
    }
}
