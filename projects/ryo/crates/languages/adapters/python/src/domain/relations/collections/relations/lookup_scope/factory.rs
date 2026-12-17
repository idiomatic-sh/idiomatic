//! Construct the worker's `lookup_scope` reader.
use super::item::LookupScopeItem;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::model_view::types::PythonFile;
use ryo_language::Instruments;
use ryo_language::LookupScope;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W, K>(
    instruments: I,
    bindings: Arc<W>,
    keyed: Arc<K>,
) -> impl for<'a> KeyedFillBindingServicePort<
    Instruments = I,
    Relation = LookupScope,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: BindingFactsServicePort + Send + Sync + 'static,
    K: KeyedRowsServicePort + Send + Sync + 'static,
{
    LookupScopeItem::new(instruments, bindings, keyed)
}
