//! Bind the provider, pack policy and instrumentation.
use super::concepts::directives::interface::DirectivesServicePort;
use super::interface::SharedFlowServicePort;
use super::service::SharedFlowService;
use crate::anchor_match::interface::AnchorMatchServicePort;
use instrumentation::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;

/// Create one native worker.
pub fn new<'a>(
    directives: impl DirectivesServicePort + 'a,
    worker: &'a impl SyntaxStreamServicePort,
    policy: &'a impl PolicyServicePort,
    sessions: impl AnchorMatchServicePort + 'a,
    instruments: impl Instruments,
) -> impl SharedFlowServicePort + 'a {
    SharedFlowService::new(directives, worker, policy, sessions, instruments)
}
