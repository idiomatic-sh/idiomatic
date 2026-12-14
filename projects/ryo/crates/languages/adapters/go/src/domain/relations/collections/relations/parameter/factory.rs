//! Construct this worker's `parameter` reader.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::signatures::interface::WriteSignatures;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<Instruments = I> + Send + Sync + 'static,
    reader: impl WriteSignatures + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = ryo_language::Parameter, File<'a> = GoFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ParameterItem::new(instruments, views, reader)
}
