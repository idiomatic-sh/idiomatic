//! Construct the worker's `prose` reader.
use super::item::ProseItem;
use crate::domain::file_view::types::MarkdownFile;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use crate::domain::walked_prose::interface::WalkedProseServicePort;
use ryo_language::Instruments;
use ryo_language::Prose;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    model: impl WalkedModelServicePort<I>,
    prose: impl WalkedProseServicePort<I>,
) -> impl for<'f> FillBindingServicePort<Instruments = I, Relation = Prose, File<'f> = MarkdownFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ProseItem::new(instruments, model, prose)
}
