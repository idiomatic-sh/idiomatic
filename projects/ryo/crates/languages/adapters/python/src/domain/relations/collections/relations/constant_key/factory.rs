//! Construct the worker's `constant_key` reader.
use super::item::ConstantKeyItem;
use crate::domain::key_facts::interface::KeyFactsServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::ConstantKey;
use ryo_language::Instruments;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    instruments: I,
    nodes: G,
    keys: impl KeyFactsServicePort + Send + Sync + 'static,
) -> impl for<'a> KeyedFillBindingServicePort<
    Instruments = I,
    Relation = ConstantKey,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    ConstantKeyItem::new(instruments, nodes, keys)
}
