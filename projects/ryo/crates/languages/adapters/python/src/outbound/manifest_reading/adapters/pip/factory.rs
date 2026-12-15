//! Bind the pip reader to the selected project policies and kit.
use super::adapter::ManifestReadingPipAdapter;
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::interface::{ManifestReadingOutboundPort, RequirementPorts};
use crate::outbound::manifest_reading::types::AvailableManifests;
use ryo_language::Instruments;

/// Construct the pip adapter behind the manifest reading contract.
pub(crate) fn new<I, P, D>(
    requirements: RequirementPorts<P, D>,
    instruments: I,
    available: AvailableManifests,
) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    P: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
{
    ManifestReadingPipAdapter::new(requirements, instruments, available)
}
