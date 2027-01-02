//! Factory constructing a measured flat preorder AST traversal bound to one tree and visitor.

use super::interface::{FlatPreorderServicePort, SliceTreeServicePort};
use super::service::FlatPreorderService;
use crate::walk::concepts::syntax_tree::interface::PreorderVisitorServicePort;
use instrumentation::Instruments;

/// Bind `instruments`, `tree`, and `visitor` into a zero-overhead [`FlatPreorderServicePort`].
#[must_use = "use the constructed flat preorder service to execute the preorder walk"]
pub fn new<'a, I, T, V>(
    instruments: I,
    tree: &'a T,
    visitor: &'a mut V,
) -> impl FlatPreorderServicePort<Tree = T> + 'a
where
    I: Instruments + 'a,
    T: SliceTreeServicePort + ?Sized,
    V: PreorderVisitorServicePort<T::Node>,
{
    FlatPreorderService::new(instruments, tree, visitor)
}
