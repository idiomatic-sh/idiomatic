//! Construct the worker's `comment` reader.
use super::item::CommentItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::HtmlFile;
use ryo_language::Comment;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl FileViewServicePort<I> + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<Instruments = I, Relation = Comment, File<'f> = HtmlFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CommentItem::new(instruments, view)
}
