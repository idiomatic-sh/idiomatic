//! Construct the worker's `static_import` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    targets: impl crate::domain::walked_targets::interface::WalkedTargetsServicePort<I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::StaticImport,
    File<'f> = crate::domain::file_view::types::CssFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::StaticImportItem::new(instruments, targets)
}
