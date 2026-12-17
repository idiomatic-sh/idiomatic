//! Construct this worker's `syntax_error` reader.

use super::item::SyntaxErrorItem;
use crate::domain::file_view::types::GoFile;
use ryo_language::Instruments;
use ryo_language::SyntaxError;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;
/// Bind the worker's reader for this relation.
pub(crate) fn new<I>(
    instruments: I,
    diagnostics: impl DiagnosticRows + Send + Sync + 'static,
) -> impl for<'f> FillBindingServicePort<File<'f> = GoFile<'f>, Instruments = I, Relation = SyntaxError>
+ Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SyntaxErrorItem::new(instruments, diagnostics)
}
