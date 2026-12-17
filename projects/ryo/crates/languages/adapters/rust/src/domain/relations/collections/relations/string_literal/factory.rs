//! Construct this worker's `string_literal` reader.
use super::item::StringLiteralItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::string_literals::interface::StringLiteralsServicePort;
use ryo_language::Instruments;
use ryo_language::StringLiteral;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl StringLiteralsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = StringLiteral,
    File<'a> = FileParts<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    StringLiteralItem::new(instruments, writer)
}
