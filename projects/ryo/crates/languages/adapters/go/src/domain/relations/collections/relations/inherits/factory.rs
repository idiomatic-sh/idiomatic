//! Construct this worker's `inherits` reader.

use super::item::InheritsItem;
use crate::domain::fields::interface::FieldsServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNamesServicePort;
use crate::domain::signature_lookup::interface::SignatureLookupServicePort;
use ryo_language::Inherits;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl GoNamesServicePort + Send + Sync + 'static,
    fields: impl FieldsServicePort + Send + Sync + 'static,
    signatures: impl SignatureLookupServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Inherits>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    InheritsItem::new(instruments, reader, fields, signatures)
}
