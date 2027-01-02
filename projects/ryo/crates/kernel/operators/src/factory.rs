//! Bind the caller-selected provider, walk runner, and recorder into the direct-match executor.

use crate::direct_match::interface::DirectMatchServicePort;
use crate::walk_runner::interface::WalkRunnerServicePort;
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use std::ops::Deref;

/// Construct the canonical direct-match executor from edge-selected ports.
#[must_use = "use the direct-match service to execute compiled programs"]
pub fn new<P, R, I>(provider: P, runner: R, instruments: I) -> impl DirectMatchServicePort
where
    P: Deref,
    P::Target: SyntaxTreeProviderServicePort,
    R: WalkRunnerServicePort,
    I: Instruments,
{
    crate::direct_match::factory::new(provider, runner, instruments)
}
