//! Factory for the profiled `WalkRunnerServicePort`.

use super::concepts::walk_pass::interface::WalkPassServicePort;
use super::interface::WalkRunnerServicePort;
use super::service::WalkRunnerService;
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::matcher::interface::MatcherServicePort;
use crate::direct_match::concepts::trie_dispatch::interface::TrieDispatchServicePort;
use instrumentation::Instruments;

/// Construct a profiled `WalkRunnerServicePort` from edge-selected collaborator ports.
#[must_use = "use the walk runner to screen and walk files"]
pub fn new<P, M, Td, E, I>(
    pass: P,
    matcher: M,
    trie_dispatch: Td,
    evaluator: E,
    instruments: I,
) -> impl WalkRunnerServicePort
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: TrieDispatchServicePort,
    E: EvaluatorServicePort,
    I: Instruments,
{
    WalkRunnerService::new(pass, matcher, trie_dispatch, evaluator, instruments)
}
