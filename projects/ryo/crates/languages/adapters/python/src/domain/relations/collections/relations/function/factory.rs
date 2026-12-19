//! Construct the worker's `function` reader.
use super::item::FunctionItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Function;
use ryo_language::Instruments;
use ryo_language::connection::concepts::keyed_fill_binding::interface::KeyedFillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
) -> impl for<'a> KeyedFillBindingServicePort<
    Instruments = I,
    Relation = Function,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    FunctionItem::new(spelling, instruments, nodes)
}
