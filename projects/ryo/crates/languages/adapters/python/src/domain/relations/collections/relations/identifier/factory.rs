//! Construct the worker's `identifier` reader.
use super::item::IdentifierItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Identifier;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    instruments: I,
    nodes: G,
    spelling: impl NameBatchServicePort,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = Identifier,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    IdentifierItem::new(instruments, nodes, spelling)
}
