//! Construct the worker's `literal_properties` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::LiteralProperties,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::literal_facts::interface::WriteLiteralFacts + Send + Sync + 'static,
{
    super::item::LiteralPropertiesItem::new(instruments, writer)
}
