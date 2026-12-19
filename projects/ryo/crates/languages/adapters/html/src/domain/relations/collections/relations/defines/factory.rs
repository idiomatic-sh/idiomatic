//! Construct the worker's `defines` reader.
use super::item::DefinesItem;
use crate::domain::file_view::types::HtmlFile;
use crate::domain::walked_values::interface::WalkedValuesServicePort;
use ryo_language::Defines;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    values: impl WalkedValuesServicePort<I> + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<Instruments = I, Relation = Defines, File<'f> = HtmlFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DefinesItem::new(instruments, values)
}
