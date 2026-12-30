//! Factory constructing a measured preorder token collector bound to one syntax tree.

use super::interface::TokenCollectorServicePort;
use super::service::TokenCollectorService;
use crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use instrumentation::Instruments;

/// Bind `instruments` and `tree` into a zero-allocation [`TokenCollectorServicePort`].
#[must_use = "use the constructed token collector to gather subtree or file tokens"]
pub fn new<'a, I, T>(
    instruments: I,
    tree: &'a T,
) -> impl TokenCollectorServicePort<Node = T::Node> + 'a
where
    I: Instruments + 'a,
    T: SyntaxTreeServicePort + ?Sized,
{
    TokenCollectorService::new(instruments, tree)
}
