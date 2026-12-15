//! Construct this worker's `scope` reader.
use super::item::ScopeItem;
use crate::domain::file_view::types::GoFile;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::{FillItem, Instruments, Scope};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    scopes: impl ScopesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Scope, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ScopeItem::new(instruments, scopes)
}
