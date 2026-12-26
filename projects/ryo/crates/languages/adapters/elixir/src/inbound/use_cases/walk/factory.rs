//! Factory constructing the Elixir walk use case.

use super::use_case::WalkUseCaseImpl;
use crate::domain::syntax::interface::SyntaxServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a reusable Elixir `SyntaxTreeProviderServicePort + PolicyServicePort`.
pub(crate) const fn new<Y, Tr>(
    syntax: Y,
    tree: Tr,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    Y: SyntaxServicePort + Clone,
    Tr: SyntaxTreeOutboundPort + Clone,
{
    WalkUseCaseImpl::new(syntax, tree)
}
