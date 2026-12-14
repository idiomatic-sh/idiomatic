//! Construct the worker's `inherits` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort<Instruments = I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Inherits,
    File<'f> = crate::domain::file_view::types::TypeScriptFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::InheritsItem::new(instruments, names)
}
