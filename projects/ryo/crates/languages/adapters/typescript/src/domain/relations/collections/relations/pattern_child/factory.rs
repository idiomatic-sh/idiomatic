//! Construct the worker's `pattern_child` reader.
use super::item::PatternChildItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::PatternsServicePort;
use ryo_language::{FillItem, Instruments, PatternChild};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    patterns: impl PatternsServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = PatternChild, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    PatternChildItem::new(instruments, patterns)
}
