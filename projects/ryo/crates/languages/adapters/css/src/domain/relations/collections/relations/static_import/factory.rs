//! Construct the worker's `static_import` reader.
use super::item::StaticImportItem;
use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::{FillItem, Instruments, StaticImport};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    targets: impl WalkedTargetsServicePort<I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = StaticImport, File<'f> = CssFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    StaticImportItem::new(instruments, targets)
}
