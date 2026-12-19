//! Bind the uv reader to the selected project policies and kit.
use super::adapter::ManifestReadingUvAdapter;
use crate::domain::packages::interface::PackagesServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use ryo_language::Instruments;

/// Construct the uv adapter behind the manifest reading contract.
pub(crate) fn new<I, P>(packages: P, instruments: I) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    P: PackagesServicePort + Send + Sync,
{
    ManifestReadingUvAdapter::new(packages, instruments)
}
