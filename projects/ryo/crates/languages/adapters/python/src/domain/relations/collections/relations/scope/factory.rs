//! Construct the worker's `scope` reader.
use super::item::ScopeItem;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::model_view::types::PythonFile;
use ryo_language::Instruments;
use ryo_language::Scope;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W, K>(
    instruments: I,
    lexical: Arc<W>,
    keyed: Arc<K>,
) -> impl for<'a> KeyedFillBindingServicePort<
    Instruments = I,
    Relation = Scope,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: LexicalFactsServicePort + Send + Sync + 'static,
    K: KeyedRowsServicePort + Send + Sync + 'static,
{
    ScopeItem::new(instruments, lexical, keyed)
}
