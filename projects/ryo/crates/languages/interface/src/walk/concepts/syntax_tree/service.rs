//! Shared tree-token collection helpers for `SyntaxTreeServicePort` adapters.

use super::interface::SyntaxTreeServicePort;
use super::schema::{SyntaxToken, TokenSelection};
use crate::Flag;

/// Collect all lexical tokens and trivia owned by `node` or any of its descendants in preorder.
pub fn collect_span_tokens<T>(
    tree: &T,
    node: T::Node,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) where
    T: SyntaxTreeServicePort + ?Sized,
{
    let mut stack = vec![node];
    let mut children = Vec::new();
    while let Some(cur) = stack.pop() {
        tree.tokens(cur, selection, out);
        if tree.is_leaf(cur) == Flag::Lowered {
            children.clear();
            tree.children(cur, &mut children);
            stack.extend(children.iter().rev().copied());
        }
    }
}

/// Collect all lexical tokens and trivia across every grammar production in `tree` in preorder.
pub fn collect_file_tokens<T>(tree: &T, selection: TokenSelection, out: &mut Vec<SyntaxToken>)
where
    T: SyntaxTreeServicePort + ?Sized,
{
    collect_span_tokens(tree, tree.root(), selection, out);
}
