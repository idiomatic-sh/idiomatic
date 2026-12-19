//! Construct the worker's `flow_block` reader.
use super::item::FlowBlockItem;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::FlowBlock;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = FlowBlock,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FlowBlockItem::new(instruments)
}
