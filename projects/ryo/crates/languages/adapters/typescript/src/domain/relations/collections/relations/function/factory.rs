//! Construct the worker's `function` reader.
use super::item::FunctionItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::{FillItem, Function, Instruments};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    scopes: impl ScopesServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Function, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FunctionItem::new(instruments, scopes)
}
