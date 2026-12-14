//! Construct the worker's `string_literal` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    views: impl crate::domain::file_view::interface::FileViewServicePort,
    syntax: impl crate::domain::syntax_reading::interface::SyntaxReadingServicePort,
    names: impl crate::domain::name_facts::interface::NameFactsServicePort,
    scopes: impl crate::domain::scopes::interface::ScopesServicePort,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::StringLiteral,
    File<'f> = crate::domain::file_view::types::TypeScriptFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::StringLiteralItem::new(instruments, views, syntax, names, scopes)
}
