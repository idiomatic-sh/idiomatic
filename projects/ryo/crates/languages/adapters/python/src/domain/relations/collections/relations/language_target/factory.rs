//! Construct the worker's `language_target` reader.
use super::item::LanguageTargetItem;
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, LanguageTarget};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'a> FillItem<Instruments = I, Relation = LanguageTarget, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    LanguageTargetItem::new(instruments)
}
