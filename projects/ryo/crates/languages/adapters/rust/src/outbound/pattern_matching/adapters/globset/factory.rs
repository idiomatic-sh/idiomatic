//! Bind the `globset` adapter to the Rust provider.
use super::adapter::PatternMatchingGlobsetAdapter;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort;
use ryo_language::Instruments;

/// The `globset` matching adapter.
#[must_use = "wire the adapter into its consumer"]
pub(crate) fn new(kit: impl Instruments) -> impl PatternMatchingOutboundPort {
    PatternMatchingGlobsetAdapter::new(kit)
}
