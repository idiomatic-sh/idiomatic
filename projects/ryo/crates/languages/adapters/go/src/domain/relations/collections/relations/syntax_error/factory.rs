//! Construct this worker's `syntax_error` reader.
use super::item::SyntaxErrorItem;
use crate::domain::file_view::types::GoFile;
use ryo_language::{DiagnosticRows, FillItem, Instruments, SyntaxError};

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    diagnostics: impl DiagnosticRows + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = SyntaxError, File<'a> = GoFile<'a>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SyntaxErrorItem::new(instruments, diagnostics)
}
