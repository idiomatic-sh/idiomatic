//! Construct the worker's `syntax_error` reader.
use super::item::SyntaxErrorItem;
use crate::domain::model_view::types::PythonFile;
use ryo_language::Instruments;
use ryo_language::SyntaxError;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
use ryo_language::connection::concepts::fill_binding::interface::FillBindingServicePort;

/// Bind the caller's inputs for the worker's lifetime.
pub(crate) fn new<I>(
    instruments: I,
    diagnostics: impl DiagnosticRows + Send + Sync + 'static,
) -> impl for<'a> FillBindingServicePort<
    Instruments = I,
    Relation = SyntaxError,
    File<'a> = PythonFile<'a>,
> + Send
+ Sync
+ 'static
where
    I: Instruments,
{
    SyntaxErrorItem::new(instruments, diagnostics)
}
