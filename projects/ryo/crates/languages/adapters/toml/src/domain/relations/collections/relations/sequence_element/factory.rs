//! Construct the worker's `sequence_element` reader.

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    values: impl crate::domain::walked_values::interface::WalkedValuesServicePort<I>,
    walked: impl crate::domain::walked_documents::interface::WalkedDocumentsServicePort<I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::SequenceElement,
    File<'f> = crate::domain::file_view::types::TomlFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::SequenceElementItem::new(instruments, values, walked)
}
