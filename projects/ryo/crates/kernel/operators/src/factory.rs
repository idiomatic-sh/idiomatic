//! Bind the caller-selected provider, walk runner, and recorder into the direct-match executor.

use crate::direct_match::interface::DirectMatchServicePort;
use crate::walk_runner::interface::WalkRunnerServicePort;
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct the canonical direct-match executor from edge-selected ports.
#[must_use = "use the direct-match service to execute compiled programs"]
pub fn new<'a, P, R, I>(
    provider: &'a P,
    runner: R,
    instruments: I,
) -> impl DirectMatchServicePort + 'a
where
    P: SyntaxTreeProviderServicePort,
    R: WalkRunnerServicePort + 'a,
    I: Instruments + 'a,
{
    crate::direct_match::factory::new(provider, runner, instruments)
}
