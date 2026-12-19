//! Construct the worker's `decorates` reader.
use super::item::DecoratesItem;
use crate::domain::decorations::interface::DecorationsServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::Decorates;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    decorations: impl DecorationsServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = Decorates,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DecoratesItem::new(instruments, decorations)
}
