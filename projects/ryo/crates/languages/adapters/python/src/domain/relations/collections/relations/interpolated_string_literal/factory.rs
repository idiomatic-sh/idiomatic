//! Construct the worker's `interpolated_string_literal` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::InterpolatedStringLiteral,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::literal_facts::interface::WriteLiteralFacts + Send + Sync + 'static,
{
    super::item::InterpolatedStringLiteralItem::new(instruments, writer)
}
