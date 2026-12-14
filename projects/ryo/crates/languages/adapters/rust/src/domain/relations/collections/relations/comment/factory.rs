//! Construct this worker's `comment` reader.

use crate::domain::file_view::interface::FileViewServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort + Send + Sync + 'static,
    elements: impl ryo_language::ElementReads + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Send + Sync + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Comment,
    File<'a> = crate::domain::file_view::types::FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::CommentItem::new(instruments, view, elements, cells)
}
