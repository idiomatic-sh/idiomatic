//! Construct the worker's `string_literal` reader.
use super::item::StringLiteralItem;
use crate::domain::file_view::types::MarkdownFile;
use crate::domain::walked_prose::interface::WalkedProseServicePort;
use ryo_language::{FillItem, Instruments, StringLiteral};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    prose: impl WalkedProseServicePort<I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = StringLiteral, File<'f> = MarkdownFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    StringLiteralItem::new(instruments, prose)
}
