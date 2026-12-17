//! Construct this worker's `parameter` reader.

use super::item::ParameterItem;
use crate::domain::file_view::types::GoFile;
use crate::domain::signatures::interface::SignaturesServicePort;
use ryo_language::Instruments;
use ryo_language::Parameter;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    reader: impl SignaturesServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Parameter>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ParameterItem::new(instruments, reader)
}
