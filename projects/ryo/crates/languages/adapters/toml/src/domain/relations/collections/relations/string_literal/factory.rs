//! Construct the worker's `string_literal` reader.

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    values: impl crate::domain::walked_values::interface::WalkedValuesServicePort<I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::StringLiteral,
    File<'f> = crate::domain::file_view::types::TomlFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::StringLiteralItem::new(instruments, values)
}
