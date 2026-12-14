//! Construct the worker's `call_argument` reader.

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::CallArgument,
    File<'a> = crate::types::IndexedFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
    W: crate::domain::name_facts::interface::WriteNameFacts + Send + Sync + 'static,
{
    super::item::CallArgumentItem::new(instruments, writer)
}
