//! Construct the worker's `prose` reader.

use crate::domain::walked_model::interface::WalkedModelServicePort;
use crate::domain::walked_prose::interface::WalkedProseServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    model: impl WalkedModelServicePort<I>,
    prose: impl WalkedProseServicePort<I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Prose,
    File<'f> = crate::domain::file_view::types::MarkdownFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ProseItem::new(instruments, model, prose)
}
