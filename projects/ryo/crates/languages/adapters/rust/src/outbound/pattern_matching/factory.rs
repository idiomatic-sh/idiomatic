//! Builds the matching adapters, one function each. Every dependency arrives as a
//! parameter from the edge that composes: settings, the connection or client the edge
//! opened, shared caches. A factory builds nothing else, chooses nothing, and is called
//! only by an edge.

/// The `globset` matching adapter.
#[must_use = "discarding the returned value drops computed data"]
pub(crate) fn globset<I>(
    instruments: I,
) -> impl crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort
where
    I: ryo_language::Instruments,
{
    super::adapters::globset::adapter::PatternMatchingGlobsetAdapter { instruments }
}
