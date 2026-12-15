//! Construct this worker's `syntax_error` reader.
use super::item::SyntaxErrorItem;
use crate::domain::file_view::types::FileParts;
use crate::domain::syntax_rows::interface::SyntaxRowsServicePort;
use ryo_language::{FillItem, Instruments, SyntaxError};

/// Bind the reader to the worker's instruments and collaborators.
pub(crate) fn new<I>(
    instruments: I,
    writer: impl SyntaxRowsServicePort + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = SyntaxError, File<'a> = FileParts<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SyntaxErrorItem::new(instruments, writer)
}
