//! Shared traversal and token-collection helpers for `SyntaxTreeServicePort` adapters.

use super::interface::{PreorderVisitorServicePort, SyntaxTreeServicePort};
use super::schema::{NodeFacts, NodeInterest, SyntaxToken, TokenSelection, WalkDecision};
use crate::connection::errors::WalkError;
use crate::{ByteSpan, Flag, KindBits};

/// Initial capacity for the iterative ancestor-leave stack in flat-tree preorder walks.
const WALK_STACK_INIT_CAP: usize = 64_usize;

/// Active ancestor awaiting a balanced `visitor.leave` callback when preorder index reaches `end`.
#[derive(Clone, Copy)]
struct PendingLeave<Node> {
    /// Exclusive preorder subtree-end index at which this ancestor finishes.
    end: usize,
    /// Node handle passed to `visitor.leave`.
    node: Node,
    /// Raised when entering this node activated a `DescendStructuralOnly` scope.
    structural_only: Flag,
}

/// Walk a flat preorder node array iteratively with zero recursion, honoring engine-owned
/// `NodeInterest` and `WalkDecision` and guaranteeing balanced `enter`/`enter_ancestor`/`leave`
/// callbacks.
///
/// # Errors
/// Propagates errors returned by `node_handle`, `visitor.enter`, `visitor.enter_ancestor`,
/// or `visitor.visit_leaf`.
pub fn walk_flat_preorder<Node, V>(
    node_count: usize,
    mut kind_bits: impl FnMut(usize) -> KindBits,
    mut is_leaf: impl FnMut(usize) -> Flag,
    mut subtree_end: impl FnMut(usize) -> usize,
    mut node_handle: impl FnMut(usize) -> Result<Node, WalkError>,
    mut node_facts: impl FnMut(usize, Node) -> NodeFacts,
    visitor: &mut V,
) -> Result<(), WalkError>
where
    Node: Copy + Eq,
    V: PreorderVisitorServicePort<Node>,
{
    let mut leaves: Vec<PendingLeave<Node>> = Vec::with_capacity(WALK_STACK_INIT_CAP);
    let mut structural_only_depth = 0_usize;
    let mut idx = 0_usize;
    while idx < node_count || !leaves.is_empty() {
        if let Some(&top) = leaves.last()
            && top.end <= idx
        {
            if let Some(done) = leaves.pop() {
                if done.structural_only == Flag::Raised {
                    structural_only_depth = structural_only_depth.saturating_sub(1_usize);
                }
                visitor.leave(done.node);
            }
            continue;
        }
        if idx >= node_count {
            break;
        }
        let kind = kind_bits(idx);
        let leaf = is_leaf(idx);
        let end = subtree_end(idx).clamp(idx.saturating_add(1_usize), node_count);
        let interest = if structural_only_depth > 0_usize {
            visitor.structural_interest(kind)
        } else {
            visitor.interest(kind)
        };
        let next_idx = match interest {
            NodeInterest::SkipSubtree => end,
            NodeInterest::DescendOnly => {
                if leaf == Flag::Lowered {
                    idx.saturating_add(1_usize)
                } else {
                    end
                }
            }
            NodeInterest::AncestorsOnly if leaf == Flag::Raised => end,
            NodeInterest::Visit if leaf == Flag::Raised => {
                let node = node_handle(idx)?;
                let facts = node_facts(idx, node);
                visitor.visit_leaf(node, facts)?;
                end
            }
            NodeInterest::AncestorsOnly => {
                let node = node_handle(idx)?;
                match visitor.enter_ancestor(node, kind)? {
                    WalkDecision::Descend => {
                        leaves.push(PendingLeave {
                            end,
                            node,
                            structural_only: Flag::Lowered,
                        });
                        idx.saturating_add(1_usize)
                    }
                    WalkDecision::DescendStructuralOnly => {
                        structural_only_depth = structural_only_depth.saturating_add(1_usize);
                        leaves.push(PendingLeave {
                            end,
                            node,
                            structural_only: Flag::Raised,
                        });
                        idx.saturating_add(1_usize)
                    }
                    WalkDecision::SkipSubtree => end,
                }
            }
            NodeInterest::Visit => {
                let node = node_handle(idx)?;
                let facts = node_facts(idx, node);
                match visitor.enter(node, facts)? {
                    WalkDecision::Descend => {
                        leaves.push(PendingLeave {
                            end,
                            node,
                            structural_only: Flag::Lowered,
                        });
                        idx.saturating_add(1_usize)
                    }
                    WalkDecision::DescendStructuralOnly => {
                        structural_only_depth = structural_only_depth.saturating_add(1_usize);
                        leaves.push(PendingLeave {
                            end,
                            node,
                            structural_only: Flag::Raised,
                        });
                        idx.saturating_add(1_usize)
                    }
                    WalkDecision::SkipSubtree => end,
                }
            }
        };
        idx = next_idx;
    }
    Ok(())
}

/// Append all tokens from a span-sorted `tokens` slice contained within `span` and accepted by
/// `selection` into `out` in `O(log T + k)` time using `partition_point`.
pub fn slice_tokens_in_span(
    tokens: &[SyntaxToken],
    span: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    if span.start >= span.end {
        return;
    }
    let first_idx = tokens.partition_point(|token| token.span.start < span.start);
    let Some(tail) = tokens.get(first_idx..) else {
        return;
    };
    for &token in tail {
        if token.span.start >= span.end {
            break;
        }
        if token.span.end <= span.end
            && selection.accepts(token.kind, token.significance) == Flag::Raised
        {
            out.push(token);
        }
    }
}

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
