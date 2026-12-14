//! Construct this worker's `inherits` reader.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNames;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl GoNames + Send + Sync + 'static,
    roles: impl crate::domain::roles::interface::RolesServicePort + Send + Sync + 'static,
    signatures: impl crate::domain::signatures::interface::SignaturesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = ryo_language::Inherits, File<'a> = GoFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::InheritsItem::new(instruments, views, reader, roles, signatures)
}
