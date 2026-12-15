//! Bind the pep621 reader to the selected project policies and kit.
use super::adapter::ManifestReadingPep621Adapter;
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::interface::{ManifestReadingOutboundPort, RequirementPorts};
use ryo_language::Instruments;

/// Construct the pep621 adapter behind the manifest reading contract.
pub(crate) fn new<I, P, D>(
    requirements: RequirementPorts<P, D>,
    instruments: I,
) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    P: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
{
    ManifestReadingPep621Adapter::new(requirements, instruments)
}
