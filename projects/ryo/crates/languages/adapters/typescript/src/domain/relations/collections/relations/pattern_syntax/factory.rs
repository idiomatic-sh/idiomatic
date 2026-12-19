//! Construct the worker's `pattern_syntax` reader.
use super::item::PatternSyntaxItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::Instruments;
use ryo_language::PatternSyntax;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    patterns: impl PatternsServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = PatternSyntax,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    PatternSyntaxItem::new(instruments, patterns)
}
