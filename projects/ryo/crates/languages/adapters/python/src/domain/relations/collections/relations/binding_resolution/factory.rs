//! Construct the worker's `binding_resolution` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    instruments: I,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::BindingResolution,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::BindingResolutionItem::new(instruments)
}
