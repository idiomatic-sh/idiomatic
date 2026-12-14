//! Construct this worker's `numeric_literal` reader.

use crate::domain::numeric_literals::interface::NumericLiteralsServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl NumericLiteralsServicePort + Send + Sync + 'static,
) -> impl for<'a> ryo_language::FillItem<
    Instruments = I,
    Relation = ryo_language::NumericLiteral,
    File<'a> = crate::domain::file_view::types::FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::NumericLiteralItem::new(instruments, writer)
}
