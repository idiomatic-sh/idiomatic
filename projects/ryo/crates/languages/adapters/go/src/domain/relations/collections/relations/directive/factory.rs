//! Construct this worker's `directive` reader.

use super::item::DirectiveItem;
use crate::domain::constraints::interface::ConstraintsServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::Directive;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    constraints: impl ConstraintsServicePort + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = Directive>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DirectiveItem::new(instruments, constraints)
}
