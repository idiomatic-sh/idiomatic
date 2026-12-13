//! Builds the manifest adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes: settings, the connection or client the edge
//! opened, shared caches. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `toml` manifest adapter.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn toml<I>(
    instruments: I,
) -> impl crate::outbound::manifest::interface::ManifestOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapters::toml::adapter::ManifestTomlAdapter { instruments }
}
