//! Bind the `cargo_platform` adapter to the Rust provider.
use super::adapter::ConditionsCargoPlatformAdapter;
use crate::outbound::conditions::interface::ConditionsOutboundPort;
use ryo_language::Instruments;

/// The `cargo-platform` conditions adapter.
#[must_use = "wire the adapter into its consumer"]
pub(crate) fn new(kit: impl Instruments) -> impl ConditionsOutboundPort {
    ConditionsCargoPlatformAdapter::new(kit)
}
