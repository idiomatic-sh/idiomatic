//! Factory for the profiled `WalkRunnerServicePort`.

use super::concepts::walk_pass::interface::WalkPassServicePort;
use super::interface::WalkRunnerServicePort;
use super::service::WalkRunnerService;
use crate::direct_match::concepts::decision_dag::interface::DecisionDagServicePort;
use crate::direct_match::concepts::evaluator::interface::EvaluatorServicePort;
use crate::direct_match::concepts::matcher::interface::MatcherServicePort;
use instrumentation::Instruments;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_parser::flat_tree_validator::interface::FlatTreeValidatorServicePort;

/// Construct a profiled `WalkRunnerServicePort` from edge-selected collaborator ports.
#[must_use = "use the walk runner to screen and walk files"]
pub fn new<P, M, Td, E, L, V, I>(
    pass: P,
    matcher: M,
    decision_dag: Td,
    evaluator: E,
    scopes: L,
    validator: V,
    instruments: I,
) -> impl WalkRunnerServicePort
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
    E: EvaluatorServicePort,
    L: LexicalScopeServicePort,
    V: FlatTreeValidatorServicePort,
    I: Instruments,
{
    WalkRunnerService::new(
        pass,
        matcher,
        decision_dag,
        evaluator,
        scopes,
        validator,
        instruments,
    )
}
