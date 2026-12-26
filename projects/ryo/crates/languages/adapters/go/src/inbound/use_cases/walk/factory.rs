//! Construct the canonical Go `walk` use case behind `SyntaxTreeProviderServicePort + PolicyServicePort`.

use super::use_case::WalkUseCaseImpl;
use crate::domain::syntax::interface::SyntaxServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a reusable Go `SyntaxTreeProviderServicePort + PolicyServicePort`.
pub(crate) fn new<I, Tr, Sy>(
    instruments: I,
    tree: Tr,
    syntax: Sy,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    I: Instruments,
    Tr: SyntaxTreeOutboundPort + Clone,
    Sy: SyntaxServicePort + Clone,
{
    WalkUseCaseImpl::new(instruments, tree, syntax)
}
