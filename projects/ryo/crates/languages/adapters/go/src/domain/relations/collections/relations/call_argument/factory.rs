//! Construct this worker's `call_argument` reader.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::WriteNames;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I> + Send + Sync + 'static,
    reader: impl WriteNames + Send + Sync + 'static,
) -> impl for<'a> FillItem<
    Instruments = I,
    Relation = ryo_language::CallArgument,
    File<'a> = GoFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::CallArgumentItem::new(instruments, views, reader)
}
