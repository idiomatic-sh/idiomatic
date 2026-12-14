//! Construct the worker's `string_literal` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort<I> + Send + Sync + 'static,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::StringLiteral,
    File<'f> = crate::domain::file_view::types::HtmlFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::StringLiteralItem::new(instruments, view)
}
