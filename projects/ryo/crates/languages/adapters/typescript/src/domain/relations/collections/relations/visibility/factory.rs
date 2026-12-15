//! Construct the worker's `visibility` reader.
use super::item::VisibilityItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::visibilities::interface::VisibilitiesServicePort;
use ryo_language::{FillItem, Instruments, Visibility};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    visibilities: impl VisibilitiesServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = Visibility, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    VisibilityItem::new(instruments, visibilities)
}
