//! Construct this worker's `scope` reader.
use super::item::ScopeItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::scopes::interface::WriteScopes;
use ryo_language::{FillItem, Instruments, Scope};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl WriteScopes + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Scope, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ScopeItem::new(instruments, writer)
}
