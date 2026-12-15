//! Construct the worker's `reference` reader.
use super::item::ReferenceItem;
use crate::domain::file_view::types::CssFile;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use ryo_language::{FillItem, Instruments, Reference};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    targets: impl WalkedTargetsServicePort<I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Reference, File<'f> = CssFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ReferenceItem::new(instruments, targets)
}
