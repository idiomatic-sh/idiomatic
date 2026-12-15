//! Construct the worker's `reference` reader.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::walked_model::interface::WalkedModelServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    model: impl WalkedModelServicePort<I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Reference,
    File<'f> = crate::domain::file_view::types::MarkdownFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ReferenceItem::new(instruments, view, model)
}
