//! Construct the worker's `defines` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Defines,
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
    super::item::DefinesItem::new(instruments)
}
