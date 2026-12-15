//! Construct this worker's `call_argument` reader.
use super::item::CallArgumentItem;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::GoFile;
use crate::domain::go_names::interface::GoNamesServicePort;
use ryo_language::{CallArgument, FillItem, Instruments};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    views: impl FileViewServicePort<I> + Send + Sync + 'static,
    reader: impl GoNamesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = CallArgument, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    CallArgumentItem::new(instruments, views, reader)
}
