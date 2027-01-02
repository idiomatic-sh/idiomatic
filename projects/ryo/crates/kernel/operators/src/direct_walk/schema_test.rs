//! Schema tests and shared test token-collector helpers for `direct_walk`.

use super::schema::{AncestorFrame, WalkAction};
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree::schema::{NodeList, SyntaxTokenList, TokenSelection};
use ryo_language::{Flag, KindBits};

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

#[test]
fn direct_walk_schema_types_preserve_closed_variants() {
    let frame = AncestorFrame {
        node: 3_usize,
        kind: KindBits(1),
    };
    assert_eq!(frame.node, 3);
    assert_eq!(frame.kind, KindBits(1));
    assert_ne!(WalkAction::Descend, WalkAction::SkipSubtree);
}
