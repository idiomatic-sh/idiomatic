//! Construct the worker's `binding_shadow` reader.
use super::item::BindingShadowItem;
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::model_view::types::PythonFile;
use ryo_language::BindingShadow;
use ryo_language::Instruments;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W, K>(
    instruments: I,
    bindings: Arc<W>,
    keyed: Arc<K>,
) -> impl for<'a> KeyedFillBindingServicePort<
    Instruments = I,
    Relation = BindingShadow,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: BindingFactsServicePort + Send + Sync + 'static,
    K: KeyedRowsServicePort + Send + Sync + 'static,
{
    BindingShadowItem::new(instruments, bindings, keyed)
}
