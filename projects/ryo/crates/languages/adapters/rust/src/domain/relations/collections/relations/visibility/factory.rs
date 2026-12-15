//! Construct this worker's `visibility` reader.
use super::item::VisibilityItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::visibilities::interface::VisibilitiesServicePort;
use ryo_language::{FillItem, Instruments, Visibility};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl VisibilitiesServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = Visibility, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    VisibilityItem::new(instruments, writer)
}
