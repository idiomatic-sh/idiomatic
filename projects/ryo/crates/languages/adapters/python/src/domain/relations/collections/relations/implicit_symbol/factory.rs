//! Construct the worker's `implicit_symbol` reader.
use super::item::ImplicitSymbolItem;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::model_view::types::PythonFile;
use ryo_language::ImplicitSymbol;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    lexical: Arc<W>,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = ImplicitSymbol,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: LexicalFactsServicePort + Send + Sync + 'static,
{
    ImplicitSymbolItem::new(instruments, lexical)
}
