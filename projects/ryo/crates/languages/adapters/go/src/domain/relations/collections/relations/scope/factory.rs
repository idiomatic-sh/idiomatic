//! Construct this worker's `scope` reader.
use crate::domain::file_view::types::GoFile;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    scopes: impl crate::domain::scopes::interface::ScopesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = ryo_language::Scope, File<'a> = GoFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ScopeItem::new(instruments, scopes)
}
