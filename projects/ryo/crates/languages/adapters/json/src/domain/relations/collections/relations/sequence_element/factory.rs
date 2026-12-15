//! Construct the worker's `sequence_element` reader.

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort<Instruments = I>,
    values: impl crate::domain::walked_values::interface::WalkedValuesServicePort<I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::SequenceElement,
    File<'f> = crate::domain::file_view::types::JsonFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::SequenceElementItem::new(instruments, view, values)
}
