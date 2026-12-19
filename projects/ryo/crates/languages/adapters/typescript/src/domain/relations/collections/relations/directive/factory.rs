//! Construct the worker's `directive` reader.
use super::item::DirectiveItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::prologues::interface::ProloguesServicePort;
use ryo_language::Directive;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    prologues: impl ProloguesServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = Directive,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DirectiveItem::new(instruments, prologues)
}
