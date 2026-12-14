//! Construct this worker's `attribute_path` reader.

use crate::domain::attribute_paths::interface::AttributePathsServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl AttributePathsServicePort + Send + Sync + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::AttributePath,
    File<'a> = crate::domain::file_view::types::FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::AttributePathItem::new(instruments, writer)
}
