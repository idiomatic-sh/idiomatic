//! Compose the projection with the caller's interner and cell encoder.
use super::interface::DiagnosticsServicePort;
use super::service::DiagnosticsService;
use instrumentation::Instruments;
use ryo_relations::cells::interface::CellsServicePort;
use ryo_symbols::intern::interface::InternServicePort;
/// Bind the observer, dictionary worker and diagnostic identifier encoding.
pub fn new<I: Instruments, D: InternServicePort + Clone, C: CellsServicePort + Clone>(
    instruments: I,
    dictionaries: D,
    cells: C,
) -> impl DiagnosticsServicePort + Clone {
    DiagnosticsService::new(instruments, dictionaries, cells)
}
