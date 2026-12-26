//! Construct a reusable production-only preorder walker.

use super::concepts::file_walker::interface::FileWalkerServicePort;
use super::interface::DirectWalkServicePort;
use super::service::DirectWalkService;
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Bind the caller's parser provider, file walker, and recorder.
pub fn new(
    provider: impl SyntaxTreeProviderServicePort,
    walker: impl FileWalkerServicePort,
    instruments: impl Instruments,
) -> impl DirectWalkServicePort {
    DirectWalkService::new(provider, walker, instruments)
}
