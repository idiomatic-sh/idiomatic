//! Construct this worker's `syntax_error` reader.
use crate::domain::file_view::types::GoFile;
use ryo_language::FillItem;

/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    diagnostics: impl ryo_language::DiagnosticRows + Send + Sync + 'static,
) -> impl for<'a> FillItem<
    Instruments = I,
    Relation = ryo_language::SyntaxError,
    File<'a> = GoFile<'a, I>,
> + Send
+ Sync
+ 'static
where
    I: ryo_language::Instruments,
{
    super::item::SyntaxErrorItem::new(instruments, diagnostics)
}
