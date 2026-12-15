//! Construct the worker's `annotates` reader.
use super::item::AnnotatesItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use ryo_language::{Annotates, FillItem, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    names: impl NameFactsServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Annotates, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AnnotatesItem::new(instruments, names)
}
