//! Construct the worker's `assigns` reader.
use super::item::AssignsItem;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node_categories::interface::NodeCategoriesServicePort;
use ryo_language::Assigns;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, M, G>(
    view: Arc<M>,
    instruments: I,
    nodes: G,
    literals: impl LiteralFactsServicePort + Clone + Send + Sync + 'static,
    children: impl NodeCategoriesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<Instruments = I, Relation = Assigns, File<'a> = PythonFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
    M: ModelViewServicePort + Send + Sync + 'static,
    G: NodeServicePort + Send + Sync + 'static,
{
    AssignsItem::new(view, instruments, nodes, literals, children)
}
