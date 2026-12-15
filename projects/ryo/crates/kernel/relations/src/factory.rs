//! Bind the selected catalog collaborators without choosing implementations.
use crate::catalog::interface::CatalogServicePort;
use crate::cells::interface::CellsServicePort;
use crate::description::interface::DescriptionServicePort;
use crate::form::interface::FormServicePort;
use crate::row_writer::interface::RowWriterServicePort;
use crate::terms::interface::TermsServicePort;
use instrumentation::Instruments;

/// Use the exact reader, projection and vocabulary instances selected at the edge.
#[must_use = "use the worker's catalog to resolve a source or select its readers"]
pub fn new(
    description: impl DescriptionServicePort + Clone + Send + Sync,
    terms: impl TermsServicePort + Clone + Send + Sync,
    cells: impl CellsServicePort + Clone + Send + Sync,
    writer: impl RowWriterServicePort + Clone + Send + Sync,
    form: impl FormServicePort + Clone + Send + Sync,
    instruments: impl Instruments,
) -> impl CatalogServicePort + Send + Sync {
    crate::catalog::factory::new(description, terms, cells, writer, form, instruments)
}
