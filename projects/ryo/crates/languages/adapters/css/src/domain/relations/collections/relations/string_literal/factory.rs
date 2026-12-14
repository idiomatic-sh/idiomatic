//! Construct the worker's `string_literal` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    targets: impl crate::domain::walked_targets::interface::WalkedTargetsServicePort<I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::StringLiteral,
    File<'f> = crate::domain::file_view::types::CssFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::StringLiteralItem::new(instruments, targets)
}
