//! Factories for `direct_match` pack compilation and stateless direct-pull execution.

use super::concepts::{compiler, evaluator, matcher};
use super::interface::{DirectCompileServicePort, DirectExecuteServicePort};
use super::service::{DirectCompileFacade, DirectExecuteService};
use crate::shared_flow::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use instrumentation::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a measured `DirectCompileServicePort`.
pub fn compiler<I>(instruments: I) -> impl DirectCompileServicePort
where
    I: Instruments,
{
    DirectCompileFacade::new(compiler::factory::new(instruments))
}

/// Construct a measured `DirectExecuteServicePort` bound to a zero-copy native tree provider.
pub fn executor<'a, P, Pol, I, G>(
    provider: &'a P,
    policy: &'a Pol,
    reachability: G,
    instruments: I,
) -> impl DirectExecuteServicePort + 'a
where
    P: SyntaxTreeProviderServicePort,
    Pol: PolicyServicePort,
    I: Instruments + 'a,
    G: FlowReachabilityServicePort + Send + Sync + 'a,
{
    DirectExecuteService::new(
        provider,
        policy,
        matcher::factory::new(),
        evaluator::factory::new(instruments.clone(), reachability),
        instruments,
    )
}
