//! Construct this worker's `comment` reader.

use super::item::CommentItem;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNamesServicePort;
use ryo_language::Comment;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl GoNamesServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Comment>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CommentItem::new(instruments, reader)
}
