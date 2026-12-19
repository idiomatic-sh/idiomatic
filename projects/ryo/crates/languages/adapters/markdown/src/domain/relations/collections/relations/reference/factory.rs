//! Construct the worker's `reference` reader.
use super::item::ReferenceItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownFile;
use crate::domain::walked_model::interface::WalkedModelServicePort;
use ryo_language::Instruments;
use ryo_language::Reference;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    model: impl WalkedModelServicePort<I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = Reference,
    File<'f> = MarkdownFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ReferenceItem::new(instruments, view, model)
}
