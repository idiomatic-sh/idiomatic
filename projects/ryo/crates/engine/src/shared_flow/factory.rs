//! Bind the provider, pack policy and instrumentation.
use super::interface::PolicyServicePort;
use super::interface::SharedFlowServicePort;
use super::service::SharedFlowService;
use crate::anchor_match::interface::AnchorMatchServicePort;
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;

/// Create one native worker.
pub fn new(
    worker: impl SyntaxStreamServicePort,
    policy: impl PolicyServicePort,
    sessions: impl AnchorMatchServicePort,
    instruments: impl Instruments,
) -> impl SharedFlowServicePort {
    SharedFlowService::new(worker, policy, sessions, instruments)
}
