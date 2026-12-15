//! Construct the worker's `flow_step` reader.
use super::item::FlowStepItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{FillItem, FlowStep, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I>,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = FlowStep, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FlowStepItem::new(instruments, views, syntax)
}
