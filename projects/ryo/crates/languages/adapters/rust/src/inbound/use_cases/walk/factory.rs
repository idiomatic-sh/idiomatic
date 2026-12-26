//! Bind the canonical Rust provider to its instruments, syntax vocabulary, and syntax-tree adapter.

use super::use_case::WalkUseCaseImpl;
use crate::domain::syntax::interface::SyntaxServicePort;
use crate::outbound::syntax_tree::interface::SyntaxTreeOutboundPort;
use ryo_language::Instruments;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;

/// Construct the canonical Rust syntax-tree and policy provider.
pub(crate) fn new<I, S, T>(
    instruments: I,
    syntax: S,
    syntax_tree: T,
) -> impl SyntaxTreeProviderServicePort + PolicyServicePort + Clone + Send + Sync
where
    I: Instruments,
    S: SyntaxServicePort<Instruments = I> + Clone + Send + Sync + 'static,
    T: SyntaxTreeOutboundPort + Clone,
{
    WalkUseCaseImpl::new(instruments, syntax, syntax_tree)
}
