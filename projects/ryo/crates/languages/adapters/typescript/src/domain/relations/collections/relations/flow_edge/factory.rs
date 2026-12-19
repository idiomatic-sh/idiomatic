//! Construct the worker's `flow_edge` reader.
use super::item::FlowEdgeItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::FlowEdge;
use ryo_language::Instruments;
use ryo_language::author::concepts::flow::interface::FlowServicePort;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
    vocabulary: impl FlowServicePort + Clone + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = FlowEdge,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FlowEdgeItem::new(instruments, syntax, vocabulary)
}
