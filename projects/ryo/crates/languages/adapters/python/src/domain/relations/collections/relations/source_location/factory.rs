//! Construct the worker's `source_location` reader.
use super::item::SourceLocationItem;
use crate::domain::layout_facts::interface::LayoutFactsServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::node::interface::NodeServicePort;
use ryo_language::Instruments;
use ryo_language::SourceLocation;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, G, A>(
    instruments: I,
    nodes: G,
    layout: A,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = SourceLocation,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    A: LayoutFactsServicePort + Send + Sync + 'static,
    I: Instruments,
    G: NodeServicePort + Send + Sync + 'static,
{
    SourceLocationItem::new(instruments, nodes, layout)
}
