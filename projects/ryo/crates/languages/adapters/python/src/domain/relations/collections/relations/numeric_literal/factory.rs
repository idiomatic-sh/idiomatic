//! Construct the worker's `numeric_literal` reader.
use super::item::NumericLiteralItem;
use crate::domain::model_view::types::PythonFile;
use crate::domain::numeric_literals::interface::NumericLiteralsServicePort;
use ryo_language::Instruments;
use ryo_language::NumericLiteral;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I, W>(
    instruments: I,
    writer: W,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = NumericLiteral,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
    W: NumericLiteralsServicePort + Send + Sync + 'static,
{
    NumericLiteralItem::new(instruments, writer)
}
