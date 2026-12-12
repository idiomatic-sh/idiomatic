//! Emit the enumerated potential implicit-name catalog once per physical module.

use crate::domain::lexical_facts::interface::LexicalFacts as _;
use crate::domain::lexical_facts::service::LexicalFactsService;
use crate::domain::model_view::types::PythonWalk;

/// Enumerated Python implicit-name providers; entries are potential origins, not live values.
pub(crate) struct ImplicitSymbolItem<I>(core::marker::PhantomData<I>);

ryo_language::fills! {
    ImplicitSymbolItem<I> => ryo_language::ImplicitSymbol, walk(PythonWalk<I>) |file, words, rows| {
        LexicalFactsService.implicit_symbol_rows(file, words, rows);
    }
}
