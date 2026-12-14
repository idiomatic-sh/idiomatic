//! Construct the worker's `mapping` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Mapping,
    File<'f> = crate::domain::file_view::types::TomlFile<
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
    super::item::MappingItem::new(instruments)
}
