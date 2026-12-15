//! Construct the worker's `resolves` reader.
use super::item::ResolvesItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::resolutions::interface::ResolutionsServicePort;
use ryo_language::{FillItem, Instruments, Resolves};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    resolutions: impl ResolutionsServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Resolves, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ResolvesItem::new(instruments, resolutions)
}
