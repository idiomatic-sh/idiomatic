//! Bind the zero-shadow-tree Haskell walk provider.

use super::use_case::WalkUseCaseImpl;
use crate::domain::syntax::interface::SyntaxServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a Haskell `SyntaxTreeProviderServicePort + PolicyServicePort` over `tree`.
pub(crate) fn new<Y, Tr>(
    syntax: Y,
    tree: Tr,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    Y: SyntaxServicePort + Clone + Send + Sync + 'static,
    Tr: SyntaxTreeOutboundPort + Clone,
{
    WalkUseCaseImpl::new(syntax, tree)
}
