//! Construct this worker's `attribute_path` reader.
use super::item::AttributePathItem;
use crate::domain::attribute_paths::interface::AttributePathsServicePort;
use crate::domain::file_view::types::FileParts;
use ryo_language::AttributePath;
use ryo_language::Instruments;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl AttributePathsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = AttributePath,
    File<'a> = FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    AttributePathItem::new(instruments, writer)
}
