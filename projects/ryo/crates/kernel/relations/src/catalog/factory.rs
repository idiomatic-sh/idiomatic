//! Bind the catalog reader to its vocabulary and schema collaborators.
use super::interface::CatalogServicePort;
use super::service::CatalogService;
use crate::description::interface::DescriptionServicePort;
use crate::terms::interface::TermsServicePort;
use instrumentation::Instruments;

/// Bind the caller-selected readers to the query recorder.
pub(crate) fn new(
    description: impl DescriptionServicePort + Clone + Send + Sync,
    terms: impl TermsServicePort + Clone + Send + Sync,
    instruments: impl Instruments,
) -> impl CatalogServicePort + Send + Sync {
    CatalogService::new(description, terms, instruments)
}
