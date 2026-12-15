//! Construct the worker's `syntax_error` reader.
use super::item::SyntaxErrorItem;
use crate::domain::file_view::types::JsonFile;
use ryo_language::{DiagnosticRows, FillItem, Instruments, SyntaxError};

/// Bind the worker's instruments to the reader.
pub(crate) fn new<I>(
    instruments: I,
    diagnostics: impl DiagnosticRows + Send + Sync + 'static,
) -> impl for<'f> FillItem<Instruments = I, Relation = SyntaxError, File<'f> = JsonFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SyntaxErrorItem::new(instruments, diagnostics)
}
