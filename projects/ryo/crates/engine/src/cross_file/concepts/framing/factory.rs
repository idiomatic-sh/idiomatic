//! Construct the component behind its contract.
use super::interface::FramingServicePort;
use super::service::FramingService;
use crate::cross_file::concepts::joined::interface::JoinedServicePort;
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::scan::concepts::file_relations::interface::FileRelationsServicePort;
use instrumentation::Instruments;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use std::ops::Deref;

/// Bind the selected collaborators for cross-file evaluation.
pub fn new<Cat, C, J, Validation, Readers, I, D>(
    catalog: C,
    joined: J,
    readiness: Validation,
    last_reader: Readers,
    hosts: D,
    instruments: I,
) -> impl FramingServicePort<I>
where
    D: FileRelationsServicePort + Send + Sync,
    C: Deref<Target = Cat> + Send + Sync,
    Cat: Catalog,
    J: JoinedServicePort,
    Validation: ReadinessServicePort,
    Readers: LastReaderServicePort,
    I: Instruments + Clone,
{
    FramingService::new(catalog, joined, readiness, last_reader, hosts, instruments)
}
