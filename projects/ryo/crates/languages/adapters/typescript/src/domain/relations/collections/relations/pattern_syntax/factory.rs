//! Construct the worker's `pattern_syntax` reader.
use super::item::PatternSyntaxItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::{FillItem, Instruments, PatternSyntax};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    patterns: impl PatternsServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = PatternSyntax, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    PatternSyntaxItem::new(instruments, patterns)
}
