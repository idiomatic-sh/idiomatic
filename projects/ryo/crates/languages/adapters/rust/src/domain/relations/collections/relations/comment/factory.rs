//! Construct this worker's `comment` reader.
use super::item::CommentItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::syntax_rows::interface::SyntaxRowsServicePort;
use ryo_language::{Comment, FillItem, Instruments};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl SyntaxRowsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Comment, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CommentItem::new(instruments, writer)
}
