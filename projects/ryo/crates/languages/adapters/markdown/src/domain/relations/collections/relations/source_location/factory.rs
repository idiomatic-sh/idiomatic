//! Construct the worker's `source_location` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::SourceLocation,
    File<'f> = crate::domain::file_view::types::MarkdownFile<
        'f,
        crate::domain::file_view::types::FileViews<I>,
        I,
    >,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::SourceLocationItem::new(instruments)
}
