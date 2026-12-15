//! Construct the worker's `string_literal` reader.
use super::item::StringLiteralItem;
use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::{FillItem, Instruments, StringLiteral};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    targets: impl WalkedTargetsServicePort<I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = StringLiteral, File<'f> = CssFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    StringLiteralItem::new(instruments, targets)
}
