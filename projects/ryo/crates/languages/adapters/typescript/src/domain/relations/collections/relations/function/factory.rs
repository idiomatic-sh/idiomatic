//! Construct the worker's `function` reader.
use super::item::FunctionItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::Function;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    scopes: impl ScopesServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = Function,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    FunctionItem::new(instruments, scopes)
}
