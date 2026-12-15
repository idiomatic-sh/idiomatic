//! Construct the worker's `syntax_error` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    diagnostics: impl ryo_language::DiagnosticRows + Send + Sync + 'static,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::SyntaxError,
    File<'f> = crate::domain::file_view::types::MarkdownFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::SyntaxErrorItem::new(instruments, diagnostics)
}
