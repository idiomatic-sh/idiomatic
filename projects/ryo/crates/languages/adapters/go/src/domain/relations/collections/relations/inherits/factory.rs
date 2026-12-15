//! Construct this worker's `inherits` reader.
use super::item::InheritsItem;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use ryo_language::{FillItem, Inherits, Instruments};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl GoNamesServicePort + Send + Sync + 'static,
    fields: impl FieldsServicePort + Send + Sync + 'static,
    signatures: impl SignatureLookupServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Inherits, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    InheritsItem::new(instruments, views, reader, fields, signatures)
}
