//! Construct the worker's `annotates` reader.
use super::item::AnnotatesItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node_categories::interface::NodeCategoriesServicePort;
use ryo_language::Annotates;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G>(
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
    children: impl NodeCategoriesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = Annotates,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    AnnotatesItem::new(spelling, instruments, nodes, children)
}
