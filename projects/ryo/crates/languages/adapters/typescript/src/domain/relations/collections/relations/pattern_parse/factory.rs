//! Construct the worker's `pattern_parse` reader.

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    patterns: impl crate::domain::patterns::interface::PatternsServicePort<Instruments = I>,
) -> impl for<'f> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::PatternParse,
    File<'f> = crate::domain::file_view::types::TypeScriptFile<'f, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::PatternParseItem::new(instruments, patterns)
}
