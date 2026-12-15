//! Construct the worker's `syntax_error` reader.
use super::item::SyntaxErrorItem;
use crate::types::IndexedFile;
use ryo_language::{DiagnosticRows, FillItem, Instruments, SyntaxError};

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    instruments: I,
    diagnostics: impl DiagnosticRows + Send + Sync + 'static,
) -> impl for<'a> FillItem<Instruments = I, Relation = SyntaxError, File<'a> = IndexedFile<'a, I>>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SyntaxErrorItem::new(instruments, diagnostics)
}
