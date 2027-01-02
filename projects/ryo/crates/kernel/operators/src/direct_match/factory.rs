//! Factory for the canonical direct-pull executor.

use super::interface::DirectMatchServicePort;
use super::service::DirectMatchService;
use crate::walk_runner::interface::WalkRunnerServicePort;
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use std::ops::Deref;

/// Construct a measured `DirectMatchServicePort` with all collaborators injected at the edge.
pub(crate) fn new<P, R, I>(provider: P, runner: R, instruments: I) -> impl DirectMatchServicePort
where
    P: Deref,
    P::Target: SyntaxTreeProviderServicePort,
    R: WalkRunnerServicePort,
    I: Instruments,
{
    DirectMatchService::new(provider, runner, instruments)
}
