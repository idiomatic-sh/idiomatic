//! Install the caller's collaborators once, before processing any requests.
use super::{interface::AdmissionServicePort, service::AdmissionService};
use instrumentation::Instruments;
use ryo_relations::catalog::interface::Catalog;

/// Bind the collaborators and recorder selected by the loader.
pub(crate) fn new(
    catalog: impl Catalog + Send + Sync,
    instruments: impl Instruments,
) -> impl AdmissionServicePort {
    AdmissionService::new(catalog, instruments)
}
