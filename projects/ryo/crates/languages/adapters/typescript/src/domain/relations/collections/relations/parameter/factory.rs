//! Construct the worker's `parameter` reader.
use super::item::ParameterItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use ryo_language::{FillItem, Instruments, Parameter};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    names: impl NameFactsServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Parameter, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ParameterItem::new(instruments, names)
}
