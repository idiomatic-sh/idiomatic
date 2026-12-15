//! Assemble the typed row projection with the supplied encoder and report delivery.
use super::interface::FormServicePort;
use super::service::FormService;
use crate::cells::interface::CellsServicePort;
use crate::row_writer::interface::RowWriterServicePort;
use instrumentation::Instruments;

/// Bind the selected services to a single recorder.
pub(crate) fn new(
    encoder: impl CellsServicePort + Clone + Send + Sync,
    reports: impl RowWriterServicePort + Clone + Send + Sync,
    instruments: impl Instruments,
) -> impl FormServicePort + Clone + Send + Sync {
    FormService::new(encoder, reports, instruments)
}
