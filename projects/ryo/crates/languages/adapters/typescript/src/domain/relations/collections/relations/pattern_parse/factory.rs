//! Construct the worker's `pattern_parse` reader.
use super::item::PatternParseItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::Instruments;
use ryo_language::PatternParse;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    patterns: impl PatternsServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = PatternParse,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    PatternParseItem::new(instruments, patterns)
}
