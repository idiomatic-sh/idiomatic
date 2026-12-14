//! Construct the worker's `numeric_literal` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::NumericLiteral,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::numeric_literals::interface::WriteNumericLiterals + Send + Sync + 'static,
{
    super::item::NumericLiteralItem::new(instruments, writer)
}
