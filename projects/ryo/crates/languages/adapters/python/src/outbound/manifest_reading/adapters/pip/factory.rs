//! Bind the pip reader to the selected project policies and kit.

use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::interface::RequirementPorts;

/// Construct the pip adapter behind the manifest reading contract.
pub(crate) fn new<I, P, D>(
    requirements: RequirementPorts<P, D>,
    instruments: I,
    available: crate::outbound::manifest_reading::types::AvailableManifests,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
{
    super::adapter::ManifestReadingPipAdapter::new(requirements, instruments, available)
}
