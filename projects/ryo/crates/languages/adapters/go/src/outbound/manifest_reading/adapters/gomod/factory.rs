//! Construct the manifest reading adapter for one worker.

use super::adapter::ManifestReadingGomodAdapter;
use crate::domain::literals::interface::LiteralTextServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;
use ryo_language::Instruments;
/// Bind the worker's instruments and selected policies.
pub(crate) fn new<I, L>(literals: L, instruments: I) -> impl ManifestReadingOutboundPort
where
    I: Instruments,
    L: LiteralTextServicePort + Send + Sync,
{
    ManifestReadingGomodAdapter::new(literals, instruments)
}
