//! Bind the pipenv reader to the selected project policies and kit.
use super::adapter::ManifestReadingPipenvAdapter;
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::interface::{ManifestReadingOutboundPort, RequirementPorts};
use ryo_language::Instruments;

/// Construct the pipenv adapter behind the manifest reading contract.
pub(crate) fn new<I, P, D>(
    requirements: RequirementPorts<P, D>,
    instruments: I,
) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    P: PackagesServicePort + Send + Sync,
    D: DependenciesServicePort + Send + Sync,
{
    ManifestReadingPipenvAdapter::new(requirements, instruments)
}
