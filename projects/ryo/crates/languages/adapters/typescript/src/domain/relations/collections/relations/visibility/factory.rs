//! Construct the worker's `visibility` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    visibilities: impl crate::domain::visibilities::interface::VisibilitiesServicePort<Instruments = I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Visibility,
    File<'f> = crate::domain::file_view::types::TypeScriptFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::VisibilityItem::new(instruments, visibilities)
}
