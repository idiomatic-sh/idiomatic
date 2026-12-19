//! Bind the poetry reader to the selected project policies and kit.
use super::adapter::ManifestReadingPoetryAdapter;
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::interface::{ManifestReadingOutboundPort, RequirementPorts};
use ryo_language::Instruments;

/// Construct the poetry adapter behind the manifest reading contract.
pub(crate) fn new<I, P, D>(
    requirements: RequirementPorts<P, D>,
    instruments: I,
) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    P: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
{
    ManifestReadingPoetryAdapter::new(requirements, instruments)
}
