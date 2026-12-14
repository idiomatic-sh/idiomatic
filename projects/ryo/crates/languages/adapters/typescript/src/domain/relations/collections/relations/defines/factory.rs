//! Construct the worker's `defines` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort,
    bindings: impl crate::domain::bindings::interface::BindingsServicePort,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::Defines,
    File<'f> = crate::domain::file_view::types::TypeScriptFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::DefinesItem::new(instruments, views, syntax, names, bindings)
}
