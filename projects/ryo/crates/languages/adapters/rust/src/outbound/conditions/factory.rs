//! Builds the conditions adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes: settings, the connection or client the edge
//! opened, shared caches. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `cargo-platform` conditions adapter.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn cargo_platform<I>(
    instruments: I,
) -> impl crate::outbound::conditions::interface::ConditionsOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapters::cargo_platform::adapter::ConditionsCargoPlatformAdapter { instruments }
}
