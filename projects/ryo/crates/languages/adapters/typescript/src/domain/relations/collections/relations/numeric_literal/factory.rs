//! Construct the worker's `numeric_literal` reader.
use super::item::NumericLiteralItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{FillItem, Instruments, NumericLiteral};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
) -> impl for<'f> FillItem<Instruments = I, Relation = NumericLiteral, File<'f> = TypeScriptFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    NumericLiteralItem::new(instruments, syntax)
}
