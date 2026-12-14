//! Construct the worker's `source_location` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort<I> + Send + Sync + 'static,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::SourceLocation,
    File<'f> = crate::domain::file_view::types::HtmlFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::SourceLocationItem::new(instruments, view)
}
