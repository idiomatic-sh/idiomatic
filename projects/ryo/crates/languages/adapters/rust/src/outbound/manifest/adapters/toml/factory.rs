//! Bind the `toml` adapter to the Rust provider.

use crate::outbound::manifest::interface::ManifestOutboundPort;
use ryo_language::Instruments;

/// The `toml` manifest adapter.
#[must_use = "wire the adapter into its consumer"]
pub(crate) fn new(kit: impl Instruments) -> impl ManifestOutboundPort {
    super::adapter::ManifestTomlAdapter::new(kit)
}
