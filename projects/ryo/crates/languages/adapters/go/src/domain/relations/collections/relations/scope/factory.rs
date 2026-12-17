//! Construct this worker's `scope` reader.

use super::item::ScopeItem;
use crate::domain::file_view::types::GoFile;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::Instruments;
use ryo_language::Scope;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    scopes: impl ScopesServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Scope>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    ScopeItem::new(instruments, scopes)
}
