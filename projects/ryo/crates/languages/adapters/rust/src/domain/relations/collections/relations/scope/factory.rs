//! Construct this worker's `scope` reader.
use super::item::ScopeItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::Instruments;
use ryo_language::Scope;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl ScopesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<Instruments = I, Relation = Scope, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ScopeItem::new(instruments, writer)
}
