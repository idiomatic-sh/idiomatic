//! Construct this worker's `directive` reader.
use super::item::DirectiveItem;
use crate::domain::constraints::interface::ConstraintsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use ryo_language::{Directive, FillItem, Instruments};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    constraints: impl ConstraintsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Directive, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    DirectiveItem::new(instruments, views, constraints)
}
