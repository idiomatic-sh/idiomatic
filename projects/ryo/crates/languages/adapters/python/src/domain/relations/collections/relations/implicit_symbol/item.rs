//! Emit the enumerated potential implicit-name catalog once per physical module.

use crate::domain::lexical_facts::interface::WriteLexicalFacts;
use crate::domain::model_view::interface::SemanticsAccess as _;
use crate::domain::relations::types::PythonFile;

/// Enumerated Python implicit-name providers; entries are potential origins, not live values.
pub(crate) struct ImplicitSymbolItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ImplicitSymbolItem<I> => ryo_language::ImplicitSymbol, file('f, PythonFile<'f, I>) readers(readers: WriteLexicalFacts) |file, words, rows| {
        readers.implicit_symbol_rows(|part| file.semantics(part), words, rows);
    }
}
