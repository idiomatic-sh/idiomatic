//! Construct the worker's `static_call` reader.
use super::item::StaticCallItem;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::name_facts::interface::NameSyntaxServicePort;
use crate::domain::node::interface::NodeServicePort;
use crate::domain::node_categories::interface::NodeCategoriesServicePort;
use ryo_language::Instruments;
use ryo_language::StaticCall;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
use std::sync::Arc;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, M, G>(
    names: impl NameSyntaxServicePort + Send + Sync + 'static,
    view: Arc<M>,
    spelling: impl NameBatchServicePort,
    instruments: I,
    nodes: G,
    children: impl NodeCategoriesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = StaticCall,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    M: ModelViewServicePort + Send + Sync + 'static,
    G: NodeServicePort + Send + Sync + 'static,
{
    StaticCallItem::new(names, view, spelling, instruments, nodes, children)
}
