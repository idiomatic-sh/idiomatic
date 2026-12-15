//! Construct the worker's `pattern_parse` reader.
use super::item::PatternParseItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::{FillItem, Instruments, PatternParse};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    patterns: impl PatternsServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = PatternParse, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    PatternParseItem::new(instruments, patterns)
}
