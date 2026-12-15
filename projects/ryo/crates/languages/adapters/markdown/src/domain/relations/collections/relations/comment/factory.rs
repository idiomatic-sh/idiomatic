//! Construct the worker's `comment` reader.

use crate::domain::file_view::interface::FileViewServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Comment,
    File<'f> = crate::domain::file_view::types::MarkdownFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::CommentItem::new(instruments, view)
}
