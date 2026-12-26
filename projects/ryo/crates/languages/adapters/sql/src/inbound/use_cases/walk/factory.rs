//! Construct the canonical SQL walk use case.

use super::use_case::WalkUseCaseImpl;
use crate::domain::syntax::interface::SyntaxServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct a reusable SQL `SyntaxTreeProviderServicePort + PolicyServicePort`.
#[must_use = "constructs the SQL walk provider use case"]
pub(crate) const fn new<I, Tr, Sy>(
    instruments: I,
    tree: Tr,
    syntax: Sy,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    I: Instruments,
    Tr: SyntaxTreeOutboundPort + Clone,
    Sy: SyntaxServicePort + Send + Sync + 'static,
{
    WalkUseCaseImpl::new(instruments, tree, syntax)
}
