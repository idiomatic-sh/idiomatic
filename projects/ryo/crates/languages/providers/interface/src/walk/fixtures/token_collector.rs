//! Preorder token collector helper for `SyntaxTreeServicePort` test fakes.

use crate::Flag;
use crate::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use crate::walk::concepts::syntax_tree::schema::{NodeList, SyntaxTokenList, TokenSelection};

/// Append all tokens under `node` matching `selection` into `out` iteratively.
pub(crate) fn collect_span_tokens<T: SyntaxTreeServicePort + ?Sized>(
    tree: &T,
    node: T::Node,
    selection: TokenSelection,
    out: &mut SyntaxTokenList,
) {
    let mut stack = vec![node];
    let mut children = NodeList(Vec::new());
    while let Some(cur) = stack.pop() {
        tree.tokens(cur, selection, out);
        if tree.is_leaf(cur) == Flag::Lowered {
            children.0.clear();
            tree.children(cur, &mut children);
            stack.extend(children.0.iter().rev().copied());
        }
    }
}

/// Append all tokens in `tree` matching `selection` into `out`.
pub(crate) fn collect_file_tokens<T: SyntaxTreeServicePort + ?Sized>(
    tree: &T,
    selection: TokenSelection,
    out: &mut SyntaxTokenList,
) {
    collect_span_tokens(tree, tree.root(), selection, out);
}
