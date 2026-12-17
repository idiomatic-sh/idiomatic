//! Construct the component behind its contract.
use super::interface::FramingServicePort;
use super::service::FramingService;
use crate::cross_file::concepts::joined::interface::JoinedServicePort;
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_symbols::intern::interface::InternServicePort;
use std::sync::Arc;

/// Bind the selected collaborators for cross-file evaluation.
pub(crate) fn new<Cat, J, Validation, Readers, I, D>(
    catalog: Arc<Cat>,
    joined: J,
    readiness: Validation,
    last_reader: Readers,
    dictionaries: D,
    instruments: I,
) -> impl FramingServicePort<I>
where
    D: InternServicePort,
    Cat: Catalog + Send + Sync,
    J: JoinedServicePort,
    Validation: ReadinessServicePort,
    Readers: LastReaderServicePort,
    I: Instruments + Clone,
{
    FramingService::new(
        catalog,
        joined,
        readiness,
        last_reader,
        dictionaries,
        instruments,
    )
}
