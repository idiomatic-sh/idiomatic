//! Construct this worker's `assigns` reader.

use crate::domain::bindings::interface::WriteBindings;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl WriteBindings + Send + Sync + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Assigns,
    File<'a> = crate::domain::file_view::types::FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::AssignsItem::new(instruments, writer)
}
