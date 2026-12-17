//! Construct the worker's file view service.
use super::interface::FileViewServicePort;
use super::service::FileViewService;
use ryo_language::CellsServicePort;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;

/// Bind the worker recorder and selected inputs.
pub(crate) fn new<I>(
    instruments: I,
    dictionaries: impl Dictionaries<Instruments = I>,
    diagnostics: impl DiagnosticRows + Clone + Send + Sync + 'static,
    cells: impl CellsServicePort + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<Instruments = I>
where
    I: Instruments,
{
    FileViewService::new(instruments, dictionaries, diagnostics, cells)
}
