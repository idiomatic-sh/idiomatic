//! Construct this worker's `numeric_literal` reader.
use super::item::NumericLiteralItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::numeric_literals::interface::NumericLiteralsServicePort;
use ryo_language::Instruments;
use ryo_language::NumericLiteral;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl NumericLiteralsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = NumericLiteral,
    File<'a> = FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    NumericLiteralItem::new(instruments, writer)
}
