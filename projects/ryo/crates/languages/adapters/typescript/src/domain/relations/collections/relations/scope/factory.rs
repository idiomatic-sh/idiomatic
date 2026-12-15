//! Construct the worker's `scope` reader.
use super::item::ScopeItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::{FillItem, Instruments, Scope};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    scopes: impl ScopesServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Scope, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ScopeItem::new(instruments, scopes)
}
