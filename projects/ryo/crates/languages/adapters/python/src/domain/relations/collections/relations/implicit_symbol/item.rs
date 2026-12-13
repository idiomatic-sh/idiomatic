//! Emit the enumerated potential implicit-name catalog once per physical module.

use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::domain::relations::types::PythonFile;

/// Enumerated Python implicit-name providers; entries are potential origins, not live values.
pub(crate) struct ImplicitSymbolItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ImplicitSymbolItem<I> => ryo_language::ImplicitSymbol, file('f, PythonFile<'f, I>) |file, words, rows| {
        file.lexical.implicit_symbol_rows(file, words, rows);
    }
}
