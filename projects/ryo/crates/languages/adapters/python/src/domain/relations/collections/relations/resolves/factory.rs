//! Construct the worker's `resolves` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'a> ryo_language::KeyedFillItem<
    Instruments = I,
    Relation = ryo_language::Resolves,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ResolvesItem::new(instruments)
}
