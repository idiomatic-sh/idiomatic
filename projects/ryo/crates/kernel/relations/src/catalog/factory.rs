//! Bind the catalog reader to its vocabulary and schema collaborators.
use super::interface::CatalogServicePort;
use super::service::CatalogService;
use crate::cells::interface::CellsServicePort;
use crate::description::interface::DescriptionServicePort;
use crate::form::interface::FormServicePort;
use crate::row_writer::interface::RowWriterServicePort;
use crate::terms::interface::TermsServicePort;
use instrumentation::Instruments;

/// Bind the caller-selected readers to the query recorder.
pub(crate) fn new(
    description: impl DescriptionServicePort + Clone + Send + Sync,
    terms: impl TermsServicePort + Clone + Send + Sync,
    cells: impl CellsServicePort + Clone + Send + Sync,
    writer: impl RowWriterServicePort + Clone + Send + Sync,
    form: impl FormServicePort + Clone + Send + Sync,
    instruments: impl Instruments,
) -> impl CatalogServicePort + Send + Sync {
    CatalogService::new(description, terms, cells, writer, form, instruments)
}
