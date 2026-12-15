//! Construct the manifest reading adapter for one worker.

use crate::domain::literals::interface::LiteralTextServicePort;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort;

/// Bind the worker's instruments and selected policies.
pub(crate) fn new<I, L>(literals: L, instruments: I) -> impl ManifestReadingOutboundPort
where
    I: ryo_language::Instruments,
    L: LiteralTextServicePort + Send + Sync,
{
    super::adapter::ManifestReadingGomodAdapter::new(literals, instruments)
}
