//! Construct the worker's `scope` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    values: impl crate::domain::walked_values::interface::WalkedValuesServicePort<I>
    + Send
    + Sync
    + 'static,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Scope,
    File<'f> = crate::domain::file_view::types::HtmlFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::ScopeItem::new(instruments, values)
}
