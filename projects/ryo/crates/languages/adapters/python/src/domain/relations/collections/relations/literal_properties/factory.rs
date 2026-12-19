//! Construct the worker's `literal_properties` reader.
use super::item::LiteralPropertiesItem;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::model_view::types::PythonFile;
use ryo_language::Instruments;
use ryo_language::LiteralProperties;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = LiteralProperties,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: LiteralFactsServicePort + Send + Sync + 'static,
{
    LiteralPropertiesItem::new(instruments, writer)
}
