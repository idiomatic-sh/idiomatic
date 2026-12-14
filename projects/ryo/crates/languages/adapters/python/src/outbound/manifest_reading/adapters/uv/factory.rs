//! Bind the uv reader to the selected project policies and kit.

use crate::domain::packages::interface::PackagesServicePort;

/// Construct the uv adapter behind the manifest reading contract.
pub(crate) fn new<I, P>(
    packages: P,
    instruments: I,
) -> impl crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    P: PackagesServicePort + Send + Sync,
{
    super::adapter::ManifestReadingUvAdapter::new(packages, instruments)
}
