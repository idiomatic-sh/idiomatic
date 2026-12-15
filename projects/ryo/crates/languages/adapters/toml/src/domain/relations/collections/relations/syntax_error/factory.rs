//! Construct the worker's `syntax_error` reader.
use super::item::SyntaxErrorItem;
use crate::domain::file_view::types::TomlFile;
use ryo_language::{DiagnosticRows, FillItem, Instruments, SyntaxError};

/// Bind the worker's collaborators to the reader.
pub(crate) fn new<I>(
    instruments: I,
    diagnostics: impl DiagnosticRows + Send + Sync + 'static,
) -> impl for<'f> FillItem<Instruments = I, Relation = SyntaxError, File<'f> = TomlFile<'f>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SyntaxErrorItem::new(instruments, diagnostics)
}
