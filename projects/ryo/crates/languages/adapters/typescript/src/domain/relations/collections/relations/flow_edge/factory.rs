//! Construct the worker's `flow_edge` reader.
use super::item::FlowEdgeItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{FillItem, FlowEdge, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = FlowEdge, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FlowEdgeItem::new(instruments, syntax)
}
