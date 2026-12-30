//! Preorder token collection over a bound `SyntaxTreeServicePort`.

use crate::walk::concepts::syntax_tree::schema::{SyntaxTokenList, TokenSelection};

/// Bound preorder collector harvesting direct lexical tokens across a syntax tree or subtree.
pub trait TokenCollectorServicePort {
    /// Opaque node handle type of the bound syntax tree.
    type Node: Copy;

    /// Collect all lexical tokens and trivia owned by `node` or any of its descendants in preorder.
    fn collect_span_tokens(
        &self,
        node: Self::Node,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    );

    /// Collect all lexical tokens and trivia across every grammar production in preorder.
    fn collect_file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList);
}
