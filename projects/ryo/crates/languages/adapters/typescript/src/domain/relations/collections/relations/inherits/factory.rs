//! Construct the worker's `inherits` reader.
use super::item::InheritsItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use ryo_language::Inherits;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    names: impl NameFactsServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = Inherits,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    InheritsItem::new(instruments, names)
}
