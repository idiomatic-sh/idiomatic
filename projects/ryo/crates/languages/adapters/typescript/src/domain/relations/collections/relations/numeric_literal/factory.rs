//! Construct the worker's `numeric_literal` reader.
use super::item::NumericLiteralItem;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::Instruments;
use ryo_language::NumericLiteral;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    syntax: impl SyntaxReadingServicePort<Instruments = I>,
) -> impl for<'f> FillBindingServicePort<
    Instruments = I,
    Relation = NumericLiteral,
    File<'f> = TypeScriptFile<'f>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    NumericLiteralItem::new(instruments, syntax)
}
